//! Rentrée et installation de l'internat (socle 41, palier I8) : campagne d'installation (INT-220 à INT-224, reprend
//! NI-44 à NI-48, corrige DI-07), vœux de cohabitation (INT-225), séparations demandées, répartition proposée acceptée
//! chambre par chambre (INT-108), reconduction des réinscrits (INT-226, CIT-43), capacité réelle (INT-109), tableau de
//! rentrée (INT-265), clôture d'année (INT-229).
//!
//! Règles appliquées ici :
//! * **DI-07** : une réservation naît d'un POST authentifié, pour un élève du socle 2 dont le compte est titulaire (ou
//!   l'élève majeur lui-même, ou le responsable de l'internat) ; aucune confirmation par un GET ;
//! * **une réservation confirmée par élève et par campagne** (index unique) ; capacité du créneau contrôlée sous verrou
//!   de la campagne (`FOR UPDATE`) ; un déplacement annule et réserve dans la même transaction ;
//! * **les créneaux vus d'une famille n'ont aucune donnée personnelle** (NI-45) ;
//! * **vœux lus du seul responsable** (`internat.gerer`) ;
//! * **répartition déterministe** (§18.1 : le solveur décide, le modèle de langage n'explique qu'au lot I13) : même entrée,
//!   même proposition ; contraintes dures (public de la chambre R-IT11 et dérogations, accessibilité, interdictions de
//!   contact R-IT12, séparations demandées, capacité) puis souples (vœux mutuels, même niveau) ; **acceptée chambre par
//!   chambre**, chaque place revérifiée par l'affectation commune (`affecter_tx`, R-IT10) ;
//! * **CIT-43** : la reconduction d'un réinscrit n'est jamais tacite (S-4116 : confirmation explicite) ;
//! * **clôture d'année** : fin datée des affectations encore ouvertes (R-IT3 : rien n'est supprimé), séjours
//!   resynchronisés depuis le régime (R-IT1 : un séjour naît et finit avec le régime daté du socle 2, jamais à la main).
//!
//! Aucun test ne dépend de l'heure réelle (règle 33) : chaque commande reçoit son instant.

use crate::finances::publier;
use crate::internat_hebergement::{
    affecter_tx, regime_a_la_date_tx, synchroniser_sejours_tx, DemandeAffectation,
};
use crate::internat_repo::{map_sqlx, update_affectation_fin_tx};
use crate::internat_sorties::{eleve_majeur_tx, QuiTitulaire};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::structure_etab::structure;
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Duration, NaiveDate, NaiveTime, Utc};
use domain_eleve::{AffectationInternat, DomainError, PublicChambre, RegimeCode};
use ent_auth::{Action, Role};
use ent_events::{types, AggregateKind};
use ent_types::internat_rentree::*;
use serde_json::json;
use sqlx::PgConnection;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use uuid::Uuid;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(map_sqlx(e))
}

fn invalide(msg: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, msg)
}

fn conflit(msg: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Conflit, msg)
}

/// Motif d'affectation des places de rentrée (catalogue de 2823).
const MOTIF_RENTREE: &str = "rentree";
/// Vœux de cohabitation au plus, par élève et par année.
const VOEUX_MAX: usize = 3;
/// Jours d'une campagne au plus (garde-fou de saisie).
const JOURS_MAX: usize = 31;

// ───────────────────────── Lectures communes ─────────────────────────

/// `(date_debut, date_fin)` d'une année scolaire de l'établissement.
async fn annee_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
) -> Result<(NaiveDate, NaiveDate), EntDbError> {
    let r: Option<(NaiveDate, NaiveDate)> = sqlx::query_as(
        "SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(annee)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    r.ok_or_else(|| invalide("année scolaire inconnue pour cet établissement"))
}

/// Jour de l'établissement à un instant (fuseau de l'établissement).
async fn jour_local_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    a: DateTime<Utc>,
) -> Result<NaiveDate, EntDbError> {
    let fuseau = structure::fuseau(&mut *conn, etab).await?;
    sqlx::query_scalar("SELECT (($1::timestamptz) AT TIME ZONE $2)::date")
        .bind(a)
        .bind(fuseau)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)
}

async fn eleve_existe_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<(), EntDbError> {
    let ok: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if ok {
        Ok(())
    } else {
        Err(DomainError::NotFound.into())
    }
}

/// L'élève est interne (hébergé) à cette date d'après le régime daté du socle 2 (R-IT1, R-IT2).
async fn interne_a_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
) -> Result<bool, EntDbError> {
    Ok(regime_a_la_date_tx(conn, etab, eleve, jour)
        .await?
        .is_some_and(RegimeCode::est_heberge))
}

/// Internes à une date : élèves dont le régime daté (ou, sans période, le régime de la fiche) est « interne ».
async fn internes_a_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<Vec<Uuid>, EntDbError> {
    let lignes: Vec<(Uuid, Option<String>)> = sqlx::query_as(
        "SELECT e.id, COALESCE( \
                (SELECT p.valeur FROM ent_eleve_periode p \
                  WHERE p.etablissement_id = e.etablissement_id AND p.eleve_id = e.id AND p.kind = 'regime' \
                    AND p.date_debut <= $2 AND (p.date_fin IS NULL OR p.date_fin >= $2) \
                  ORDER BY p.date_debut DESC LIMIT 1), \
                CASE WHEN NOT EXISTS (SELECT 1 FROM ent_eleve_periode q \
                                       WHERE q.etablissement_id = e.etablissement_id AND q.eleve_id = e.id \
                                         AND q.kind = 'regime') THEN e.regime END) \
           FROM ent_eleve e \
          WHERE e.etablissement_id = $1 AND e.fusionne_dans IS NULL \
          ORDER BY e.id",
    )
    .bind(etab)
    .bind(jour)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(lignes
        .into_iter()
        .filter(|(_, r)| {
            r.as_deref()
                .and_then(RegimeCode::depuis_texte)
                .is_some_and(RegimeCode::est_heberge)
        })
        .map(|(id, _)| id)
        .collect())
}

/// Élèves qui ont une affectation couvrant ce jour, avec `(chambre, lit, numéro du lit, code de chambre)`.
async fn loges_a_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<HashMap<Uuid, (Uuid, Option<Uuid>, Option<i16>, String)>, EntDbError> {
    let lignes: Vec<(Uuid, Uuid, Option<Uuid>, Option<i16>, String)> = sqlx::query_as(
        "SELECT a.eleve_id, a.chambre_id, a.lit_id, l.numero, c.code FROM ent_internat_affectation a \
           JOIN ent_internat_chambre c ON c.etablissement_id = a.etablissement_id AND c.id = a.chambre_id \
           LEFT JOIN ent_internat_lit l ON l.etablissement_id = a.etablissement_id AND l.id = a.lit_id \
          WHERE a.etablissement_id = $1 AND a.debut <= $2 AND (a.fin IS NULL OR a.fin >= $2) \
          ORDER BY a.eleve_id, a.debut",
    )
    .bind(etab)
    .bind(jour)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(lignes
        .into_iter()
        .map(|(e, c, l, n, code)| (e, (c, l, n, code)))
        .collect())
}

/// Une séparation demandée pour l'année lie-t-elle `eleve` à un occupant de la chambre à la rentrée (affectation qui
/// couvre la rentrée ou s'ouvre après) ou à l'un des `autres` élèves placés avec lui ? Contrainte dure de
/// l'acceptation et de la reconduction.
async fn separation_dans_chambre_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
    eleve: Uuid,
    chambre: Uuid,
    rentree: NaiveDate,
    autres: &[Uuid],
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_internat_separation_rentree s \
          WHERE s.etablissement_id = $1 AND s.annee_id = $2 AND s.retire_le IS NULL \
            AND ($3 IN (s.eleve_a_id, s.eleve_b_id)) \
            AND (EXISTS (SELECT 1 FROM ent_internat_affectation a \
                          WHERE a.etablissement_id = s.etablissement_id AND a.chambre_id = $4 \
                            AND a.eleve_id IN (s.eleve_a_id, s.eleve_b_id) AND a.eleve_id <> $3 \
                            AND (a.fin IS NULL OR a.fin >= $5)) \
                 OR (CASE WHEN s.eleve_a_id = $3 THEN s.eleve_b_id ELSE s.eleve_a_id END) = ANY($6)))",
    )
    .bind(etab)
    .bind(annee)
    .bind(eleve)
    .bind(chambre)
    .bind(rentree)
    .bind(autres)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

impl PgEnt {
    /// Noms lisibles d'une liste d'élèves pour un personnel ; un élève protégé caché au tiers n'est pas nommé (E7).
    async fn noms_rentree(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conn: &mut PgConnection,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, (Option<String>, Option<String>)>, EntDbError> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let lignes: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT id, nom, prenom FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(ids)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let (_, caches) = self
            .masquer_proteges(etab, actor, role, ids, "internat.rentree")
            .await?;
        Ok(lignes
            .into_iter()
            .map(|(id, n, p)| {
                if caches.contains(&id) {
                    (id, (None, None))
                } else {
                    (id, (Some(n), Some(p)))
                }
            })
            .collect())
    }

    async fn exiger_gerer(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::InternatGerer)
            .await
    }

    async fn exiger_lire_ou_gerer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, actor, role, Action::InternatGerer)
            .await?
        {
            return Ok(());
        }
        self.fin_exiger(etab, actor, role, Action::InternatLire)
            .await
    }

    async fn est_gestionnaire(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<bool, EntDbError> {
        if !matches!(Role::parse(role), Some(r) if !matches!(r, Role::Parent | Role::Eleve)) {
            return Ok(false);
        }
        self.a_action_etablissement(etab, actor, role, Action::InternatGerer)
            .await
    }
}

// ───────────────────────── Créneaux (calcul pur) ─────────────────────────

/// Créneaux d'une campagne : pour chaque jour, de l'ouverture à la fermeture par pas de la durée (un créneau ne
/// déborde jamais la fermeture), moins les créneaux fermés. Ordonnés par jour puis heure.
pub(crate) fn creneaux_de(
    jours: &[InstallationJourDto],
    duree_min: i16,
    fermes: &HashSet<(NaiveDate, NaiveTime)>,
) -> Vec<(NaiveDate, NaiveTime, NaiveTime)> {
    let pas = Duration::minutes(i64::from(duree_min.max(1)));
    let mut out = Vec::new();
    let mut tries: Vec<&InstallationJourDto> = jours.iter().collect();
    tries.sort_by_key(|j| (j.jour, j.ouverture));
    for j in tries {
        let mut debut = j.ouverture;
        loop {
            let (fin, deborde) = debut.overflowing_add_signed(pas);
            if deborde != 0 || fin > j.fermeture || fin <= debut {
                break;
            }
            if !fermes.contains(&(j.jour, debut)) {
                out.push((j.jour, debut, fin));
            }
            debut = fin;
        }
    }
    out
}

/// Qualité de celui qui réserve pour un élève.
enum Reservant {
    Famille,
    Internat,
}

#[derive(sqlx::FromRow)]
struct CampagneLigne {
    id: Uuid,
    annee_id: Uuid,
    titre: String,
    lieu: Option<String>,
    duree_creneau_min: i16,
    familles_par_creneau: i16,
    ouverte_du: NaiveDate,
    ouverte_au: NaiveDate,
}

const COLONNES_CAMPAGNE: &str =
    "id, annee_id, titre, lieu, duree_creneau_min, familles_par_creneau, ouverte_du, ouverte_au";

async fn campagne_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
    verrou: bool,
) -> Result<CampagneLigne, EntDbError> {
    let sql = format!(
        "SELECT {COLONNES_CAMPAGNE} FROM ent_internat_installation_campagne WHERE etablissement_id = $1 AND id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    );
    sqlx::query_as::<_, CampagneLigne>(&sql)
        .bind(etab)
        .bind(campagne)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(|| DomainError::NotFound.into())
}

async fn jours_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
) -> Result<Vec<InstallationJourDto>, EntDbError> {
    let l: Vec<(NaiveDate, NaiveTime, NaiveTime)> = sqlx::query_as(
        "SELECT jour, ouverture, fermeture FROM ent_internat_installation_jour \
          WHERE etablissement_id = $1 AND campagne_id = $2 ORDER BY jour",
    )
    .bind(etab)
    .bind(campagne)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(jour, ouverture, fermeture)| InstallationJourDto {
            jour,
            ouverture,
            fermeture,
        })
        .collect())
}

async fn fermes_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
) -> Result<Vec<CreneauRefDto>, EntDbError> {
    let l: Vec<(NaiveDate, NaiveTime)> = sqlx::query_as(
        "SELECT jour, debut FROM ent_internat_installation_creneau_ferme \
          WHERE etablissement_id = $1 AND campagne_id = $2 ORDER BY jour, debut",
    )
    .bind(etab)
    .bind(campagne)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(jour, debut)| CreneauRefDto { jour, debut })
        .collect())
}

/// Réservations confirmées par créneau.
async fn occupation_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
) -> Result<HashMap<(NaiveDate, NaiveTime), i64>, EntDbError> {
    let l: Vec<(NaiveDate, NaiveTime, i64)> = sqlx::query_as(
        "SELECT jour, debut, count(*)::bigint FROM ent_internat_installation_reservation \
          WHERE etablissement_id = $1 AND campagne_id = $2 AND statut = 'confirmee' GROUP BY jour, debut",
    )
    .bind(etab)
    .bind(campagne)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter().map(|(j, d, n)| ((j, d), n)).collect())
}

#[derive(sqlx::FromRow)]
struct ReservationLigne {
    id: Uuid,
    campagne_id: Uuid,
    eleve_id: Uuid,
    jour: NaiveDate,
    debut: NaiveTime,
    par_l_internat: bool,
    statut: String,
}

const COLONNES_RESERVATION: &str = "id, campagne_id, eleve_id, jour, debut, par_l_internat, statut";

fn reservation_dto(
    r: &ReservationLigne,
    duree: i16,
    nom: (Option<String>, Option<String>),
    remplace_id: Option<Uuid>,
) -> ReservationDto {
    ReservationDto {
        id: r.id,
        campagne_id: r.campagne_id,
        eleve_id: r.eleve_id,
        nom: nom.0,
        prenom: nom.1,
        jour: r.jour,
        debut: r.debut,
        fin: r
            .debut
            .overflowing_add_signed(Duration::minutes(i64::from(duree)))
            .0,
        statut: r.statut.clone(),
        par_l_internat: r.par_l_internat,
        remplace_id,
    }
}

/// Échappement d'une valeur texte iCalendar (RFC 5545 §3.3.11).
fn ics_texte(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

impl PgEnt {
    /// Qualité du compte pour réserver ou lire la réservation d'un élève : titulaire (lien communicant, autorité
    /// parentale, garde, aucune interdiction de remise : `titulaire_pour_tx`) d'un élève mineur, élève majeur lui-même,
    /// ou responsable de l'internat. `Forbidden` sinon.
    async fn reservant_tx(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
        jour: NaiveDate,
    ) -> Result<Reservant, EntDbError> {
        match Role::parse(role) {
            Some(Role::Parent) => {
                if eleve_majeur_tx(conn, etab, eleve, jour).await? {
                    return Err(EntDbError::Forbidden);
                }
                match self
                    .titulaire_pour_tx(conn, etab, QuiTitulaire::Compte(actor), eleve, jour)
                    .await?
                {
                    Some(_) => Ok(Reservant::Famille),
                    None => Err(EntDbError::Forbidden),
                }
            }
            Some(Role::Eleve) => {
                let propre: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM ent_eleve_compte \
                      WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3)",
                )
                .bind(etab)
                .bind(actor)
                .bind(eleve)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?;
                if propre && eleve_majeur_tx(conn, etab, eleve, jour).await? {
                    Ok(Reservant::Famille)
                } else {
                    Err(EntDbError::Forbidden)
                }
            }
            _ => {
                if self.est_gestionnaire(etab, actor, role).await? {
                    self.exiger_eleve_visible(etab, actor, role, eleve).await?;
                    Ok(Reservant::Internat)
                } else {
                    Err(EntDbError::Forbidden)
                }
            }
        }
    }

    // ───────────────────────── INT-220 : configurer la campagne ─────────────────────────

    /// Crée ou remplace la campagne d'installation d'une année. Refusé si une réservation confirmée tomberait sur un
    /// créneau qui n'existe plus, fermé, ou au-delà de la nouvelle capacité : la déplacer ou l'annuler d'abord.
    pub async fn configurer_campagne_installation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &CampagneSaisieDto,
    ) -> Result<CampagneDto, EntDbError> {
        self.exiger_gerer(etab, actor, role).await?;
        let titre = s.titre.trim();
        if titre.is_empty() || titre.chars().count() > 120 {
            return Err(invalide(
                "titre de la campagne requis (120 caractères au plus)",
            ));
        }
        let lieu = s.lieu.as_deref().map(str::trim).filter(|l| !l.is_empty());
        if lieu.is_some_and(|l| l.chars().count() > 200) {
            return Err(invalide("lieu trop long (200 caractères au plus)"));
        }
        if !(5..=240).contains(&s.duree_creneau_min) {
            return Err(invalide("durée d'un créneau entre 5 et 240 minutes"));
        }
        if !(1..=50).contains(&s.familles_par_creneau) {
            return Err(invalide("familles par créneau entre 1 et 50"));
        }
        if s.ouverte_au < s.ouverte_du {
            return Err(invalide(
                "fenêtre de réservation incohérente (fin avant début)",
            ));
        }
        if s.jours.is_empty() || s.jours.len() > JOURS_MAX {
            return Err(invalide("de 1 à 31 jours d'installation"));
        }
        let mut vus = HashSet::new();
        for j in &s.jours {
            if j.fermeture <= j.ouverture {
                return Err(invalide("heure de fermeture après l'ouverture requise"));
            }
            if !vus.insert(j.jour) {
                return Err(invalide("un jour d'installation est déclaré deux fois"));
            }
        }
        let premier = s.jours.iter().map(|j| j.jour).min().unwrap_or(s.ouverte_du);
        let dernier = s.jours.iter().map(|j| j.jour).max().unwrap_or(s.ouverte_au);
        if s.ouverte_au > dernier {
            return Err(invalide(
                "la réservation ne peut rester ouverte après le dernier jour d'installation",
            ));
        }
        let fermes: HashSet<(NaiveDate, NaiveTime)> = s
            .creneaux_fermes
            .iter()
            .map(|c| (c.jour, c.debut))
            .collect();
        let creneaux = creneaux_de(&s.jours, s.duree_creneau_min, &fermes);
        if creneaux.is_empty() {
            return Err(invalide(
                "aucun créneau ouvert : vérifiez les heures et les créneaux fermés",
            ));
        }

        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (debut_annee, fin_annee) = annee_tx(&mut tx, etab, s.annee_id).await?;
        // Bornes de bon sens : l'installation se fait autour de la rentrée de l'année visée.
        if premier < debut_annee - Duration::days(120) || dernier > fin_annee {
            return Err(invalide(
                "jours d'installation hors de l'année visée (au plus 120 jours avant la rentrée)",
            ));
        }
        let existante: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_internat_installation_campagne WHERE etablissement_id = $1 AND annee_id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(s.annee_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let id = match existante {
            Some(id) => {
                // Réservations confirmées : chacune doit garder un créneau ouvert, sans dépasser la capacité.
                let occ = occupation_tx(&mut tx, etab, id).await?;
                let valides: HashSet<(NaiveDate, NaiveTime)> =
                    creneaux.iter().map(|(j, d, _)| (*j, *d)).collect();
                for ((j, d), n) in &occ {
                    if !valides.contains(&(*j, *d)) {
                        return Err(conflit(
                            "une réservation confirmée tombe sur un créneau supprimé ou fermé : déplacez-la ou annulez-la d'abord",
                        ));
                    }
                    if *n > i64::from(s.familles_par_creneau) {
                        return Err(conflit(
                            "un créneau a déjà plus de réservations que la nouvelle capacité : déplacez-en d'abord",
                        ));
                    }
                }
                sqlx::query(
                    "UPDATE ent_internat_installation_campagne SET titre = $3, lieu = $4, duree_creneau_min = $5, \
                            familles_par_creneau = $6, ouverte_du = $7, ouverte_au = $8, modifie_par = $9, modifie_le = now() \
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .bind(titre)
                .bind(lieu)
                .bind(s.duree_creneau_min)
                .bind(s.familles_par_creneau)
                .bind(s.ouverte_du)
                .bind(s.ouverte_au)
                .bind(actor)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                for sql in [
                    "DELETE FROM ent_internat_installation_jour WHERE etablissement_id = $1 AND campagne_id = $2",
                    "DELETE FROM ent_internat_installation_creneau_ferme WHERE etablissement_id = $1 AND campagne_id = $2",
                ] {
                    sqlx::query(sql)
                    .bind(etab)
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                }
                id
            }
            None => {
                let id = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO ent_internat_installation_campagne (id, etablissement_id, annee_id, titre, lieu, \
                            duree_creneau_min, familles_par_creneau, ouverte_du, ouverte_au, modifie_par) \
                     VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
                )
                .bind(id)
                .bind(etab)
                .bind(s.annee_id)
                .bind(titre)
                .bind(lieu)
                .bind(s.duree_creneau_min)
                .bind(s.familles_par_creneau)
                .bind(s.ouverte_du)
                .bind(s.ouverte_au)
                .bind(actor)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                id
            }
        };
        for j in &s.jours {
            sqlx::query(
                "INSERT INTO ent_internat_installation_jour (id, etablissement_id, campagne_id, jour, ouverture, fermeture) \
                 VALUES ($1,$2,$3,$4,$5,$6)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(j.jour)
            .bind(j.ouverture)
            .bind(j.fermeture)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let mut fermes_tries: Vec<&(NaiveDate, NaiveTime)> = fermes.iter().collect();
        fermes_tries.sort();
        for (jour, debut) in fermes_tries {
            sqlx::query(
                "INSERT INTO ent_internat_installation_creneau_ferme (id, etablissement_id, campagne_id, jour, debut) \
                 VALUES ($1,$2,$3,$4,$5)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(jour)
            .bind(debut)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        publier(
            &mut tx,
            etab,
            types::INTERNAT_INSTALLATION_CONFIGUREE,
            AggregateKind::Internat,
            id,
            None,
            json!({
                "annee_id": s.annee_id,
                "jours": s.jours.len(),
                "creneaux": creneaux.len(),
                "familles_par_creneau": s.familles_par_creneau,
                "ouverte_du": s.ouverte_du.to_string(),
                "ouverte_au": s.ouverte_au.to_string(),
            }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        let dto = self.campagne_dto_tx(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    async fn campagne_dto_tx(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
    ) -> Result<CampagneDto, EntDbError> {
        let c = campagne_tx(conn, etab, id, false).await?;
        let jours = jours_tx(conn, etab, id).await?;
        let creneaux_fermes = fermes_tx(conn, etab, id).await?;
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*)::bigint FROM ent_internat_installation_reservation \
              WHERE etablissement_id = $1 AND campagne_id = $2 AND statut = 'confirmee'",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        Ok(CampagneDto {
            id: c.id,
            annee_id: c.annee_id,
            titre: c.titre,
            lieu: c.lieu,
            duree_creneau_min: c.duree_creneau_min,
            familles_par_creneau: c.familles_par_creneau,
            ouverte_du: c.ouverte_du,
            ouverte_au: c.ouverte_au,
            jours,
            creneaux_fermes,
            reservations_confirmees: n,
        })
    }

    /// Campagne d'une année, lue par le personnel de l'internat.
    pub async fn campagne_installation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<Option<CampagneDto>, EntDbError> {
        self.exiger_lire_ou_gerer(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_internat_installation_campagne WHERE etablissement_id = $1 AND annee_id = $2",
        )
        .bind(etab)
        .bind(annee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let r = match id {
            Some(id) => Some(self.campagne_dto_tx(&mut tx, etab, id).await?),
            None => None,
        };
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    // ───────────────────────── INT-221 : créneaux restants ─────────────────────────

    async fn creneaux_dto_tx(
        conn: &mut PgConnection,
        etab: Uuid,
        c: &CampagneLigne,
        aujourdhui: NaiveDate,
    ) -> Result<CreneauxDto, EntDbError> {
        let jours = jours_tx(conn, etab, c.id).await?;
        let fermes: HashSet<(NaiveDate, NaiveTime)> = fermes_tx(conn, etab, c.id)
            .await?
            .into_iter()
            .map(|f| (f.jour, f.debut))
            .collect();
        let occ = occupation_tx(conn, etab, c.id).await?;
        let creneaux = creneaux_de(&jours, c.duree_creneau_min, &fermes)
            .into_iter()
            .filter(|(j, _, _)| *j >= aujourdhui)
            .map(|(jour, debut, fin)| {
                let pris = occ.get(&(jour, debut)).copied().unwrap_or(0);
                let restantes =
                    (i64::from(c.familles_par_creneau) - pris).clamp(0, i64::from(i16::MAX)) as i16;
                CreneauDto {
                    jour,
                    debut,
                    fin,
                    places: c.familles_par_creneau,
                    restantes,
                }
            })
            .collect();
        Ok(CreneauxDto {
            campagne_id: c.id,
            titre: c.titre.clone(),
            lieu: c.lieu.clone(),
            ouverte: c.ouverte_du <= aujourdhui && aujourdhui <= c.ouverte_au,
            ouverte_du: c.ouverte_du,
            ouverte_au: c.ouverte_au,
            creneaux,
        })
    }

    /// Ce que voit une famille : pour chaque enfant interne de l'année d'une campagne, les créneaux restants (sans
    /// donnée personnelle) et sa réservation confirmée. Un compte sans enfant interne reçoit une liste vide.
    pub async fn installation_famille_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<InstallationFamilleDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let aujourdhui = jour_local_tx(&mut tx, etab, maintenant).await?;
        let enfants: Vec<(Uuid, String)> = match Role::parse(role) {
            Some(Role::Parent) => sqlx::query_as(
                "SELECT DISTINCT e.id, e.prenom FROM ent_eleve_lien_communicant l \
                   JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id \
                  WHERE l.etablissement_id = $1 AND l.user_id = $2 ORDER BY e.id",
            ),
            Some(Role::Eleve) => sqlx::query_as(
                "SELECT e.id, e.prenom FROM ent_eleve_compte c \
                   JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id \
                  WHERE c.etablissement_id = $1 AND c.user_id = $2 ORDER BY e.id",
            ),
            _ => return Err(EntDbError::Forbidden),
        }
        .bind(etab)
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let campagnes = sqlx::query_as::<_, CampagneLigne>(&format!(
            "SELECT c.{} FROM ent_internat_installation_campagne c \
               JOIN ent_annee_scolaire a ON a.etablissement_id = c.etablissement_id AND a.id = c.annee_id \
              WHERE c.etablissement_id = $1 AND a.date_fin >= $2 ORDER BY a.date_debut, c.id",
            COLONNES_CAMPAGNE.replace(", ", ", c.")
        ))
        .bind(etab)
        .bind(aujourdhui)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for c in &campagnes {
            let (rentree, _) = annee_tx(&mut tx, etab, c.annee_id).await?;
            for (eleve, prenom) in &enfants {
                if !interne_a_tx(&mut tx, etab, *eleve, rentree).await? {
                    continue;
                }
                if self
                    .reservant_tx(&mut tx, etab, actor, role, *eleve, aujourdhui)
                    .await
                    .is_err()
                {
                    continue;
                }
                let creneaux = Self::creneaux_dto_tx(&mut tx, etab, c, aujourdhui).await?;
                let r = sqlx::query_as::<_, ReservationLigne>(&format!(
                    "SELECT {COLONNES_RESERVATION} FROM ent_internat_installation_reservation \
                      WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3 AND statut = 'confirmee'"
                ))
                .bind(etab)
                .bind(c.id)
                .bind(*eleve)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                out.push(InstallationFamilleDto {
                    eleve_id: *eleve,
                    prenom: prenom.clone(),
                    creneaux,
                    reservation: r
                        .map(|r| reservation_dto(&r, c.duree_creneau_min, (None, None), None)),
                });
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Années de répartition ouvertes aux vœux pour chaque enfant interne du compte (titulaire) ou pour l'élève lui-même :
    /// rentrées à venir où l'enfant est hébergé (l'année commencée a ses chambres attribuées). Mêmes garde-fous que la saisie (`exiger_famille_voeux`) ;
    /// un enfant que le compte ne peut pas représenter n'apparaît pas. Le mobile s'en sert pour l'identifiant d'année.
    pub async fn voeux_annees_famille_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<VoeuxAnneeFamilleDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let aujourdhui = jour_local_tx(&mut tx, etab, maintenant).await?;
        let enfants: Vec<(Uuid, String)> = match Role::parse(role) {
            Some(Role::Parent) => sqlx::query_as(
                "SELECT DISTINCT e.id, e.prenom FROM ent_eleve_lien_communicant l \
                   JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id \
                  WHERE l.etablissement_id = $1 AND l.user_id = $2 ORDER BY e.prenom, e.id",
            ),
            Some(Role::Eleve) => sqlx::query_as(
                "SELECT e.id, e.prenom FROM ent_eleve_compte c \
                   JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id \
                  WHERE c.etablissement_id = $1 AND c.user_id = $2 ORDER BY e.prenom, e.id",
            ),
            _ => return Err(EntDbError::Forbidden),
        }
        .bind(etab)
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let annees: Vec<(Uuid, String, NaiveDate)> = sqlx::query_as(
            "SELECT id, libelle, date_debut FROM ent_annee_scolaire \
              WHERE etablissement_id = $1 AND date_debut > $2 AND cloturee_le IS NULL ORDER BY date_debut, id",
        )
        .bind(etab)
        .bind(aujourdhui)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (annee_id, libelle, rentree) in &annees {
            for (eleve, prenom) in &enfants {
                if !interne_a_tx(&mut tx, etab, *eleve, *rentree).await? {
                    continue;
                }
                if self
                    .exiger_famille_voeux(&mut tx, etab, actor, role, *eleve, aujourdhui)
                    .await
                    .is_err()
                {
                    continue;
                }
                out.push(VoeuxAnneeFamilleDto {
                    annee_id: *annee_id,
                    libelle: libelle.clone(),
                    rentree: *rentree,
                    eleve_id: *eleve,
                    prenom: prenom.clone(),
                });
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Créneaux restants d'une campagne, lus par le personnel de l'internat (compteurs seulement).
    pub async fn creneaux_installation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        campagne: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<CreneauxDto, EntDbError> {
        self.exiger_lire_ou_gerer(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let aujourdhui = jour_local_tx(&mut tx, etab, maintenant).await?;
        let c = campagne_tx(&mut tx, etab, campagne, false).await?;
        let r = Self::creneaux_dto_tx(&mut tx, etab, &c, aujourdhui).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    // ───────────────────────── INT-222 à INT-224 : réserver, déplacer, annuler ─────────────────────────

    /// Réserve (ou déplace) le créneau d'installation d'un élève interne de l'année de la campagne. Le POST vaut
    /// confirmation (DI-07). Famille : fenêtre de réservation ouverte et créneau à venir ; le responsable de l'internat
    /// peut réserver pour une famille hors fenêtre (famille sans compte), jamais au-delà de la capacité.
    pub async fn reserver_installation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &ReservationSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<ReservationDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let aujourdhui = jour_local_tx(&mut tx, etab, maintenant).await?;
        eleve_existe_tx(&mut tx, etab, s.eleve_id).await?;
        let qui = self
            .reservant_tx(&mut tx, etab, actor, role, s.eleve_id, aujourdhui)
            .await?;
        // Verrou de la campagne : sérialise les réservations concurrentes (capacité des créneaux).
        let c = campagne_tx(&mut tx, etab, s.campagne_id, true).await?;
        let (rentree, _) = annee_tx(&mut tx, etab, c.annee_id).await?;
        if !interne_a_tx(&mut tx, etab, s.eleve_id, rentree).await? {
            return Err(conflit(
                "l'élève n'est pas inscrit interne pour l'année de cette campagne",
            ));
        }
        if matches!(qui, Reservant::Famille)
            && !(c.ouverte_du <= aujourdhui && aujourdhui <= c.ouverte_au)
        {
            return Err(conflit(
                "la réservation des créneaux d'installation n'est pas ouverte",
            ));
        }
        if s.jour < aujourdhui {
            return Err(conflit("ce créneau est passé"));
        }
        let jours = jours_tx(&mut tx, etab, c.id).await?;
        let fermes: HashSet<(NaiveDate, NaiveTime)> = fermes_tx(&mut tx, etab, c.id)
            .await?
            .into_iter()
            .map(|f| (f.jour, f.debut))
            .collect();
        if !creneaux_de(&jours, c.duree_creneau_min, &fermes)
            .iter()
            .any(|(j, d, _)| *j == s.jour && *d == s.debut)
        {
            return Err(invalide("créneau inconnu ou fermé pour cette campagne"));
        }
        let ancienne = sqlx::query_as::<_, ReservationLigne>(&format!(
            "SELECT {COLONNES_RESERVATION} FROM ent_internat_installation_reservation \
              WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3 AND statut = 'confirmee' FOR UPDATE"
        ))
        .bind(etab)
        .bind(c.id)
        .bind(s.eleve_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(a) = &ancienne {
            if a.jour == s.jour && a.debut == s.debut {
                return Err(conflit("ce créneau est déjà réservé pour cet élève"));
            }
        }
        let pris: i64 = sqlx::query_scalar(
            "SELECT count(*)::bigint FROM ent_internat_installation_reservation \
              WHERE etablissement_id = $1 AND campagne_id = $2 AND jour = $3 AND debut = $4 AND statut = 'confirmee'",
        )
        .bind(etab)
        .bind(c.id)
        .bind(s.jour)
        .bind(s.debut)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if pris >= i64::from(c.familles_par_creneau) {
            return Err(conflit("ce créneau est complet : choisissez-en un autre"));
        }
        if let Some(a) = &ancienne {
            sqlx::query(
                "UPDATE ent_internat_installation_reservation SET statut = 'annulee', annule_le = $3, annule_par = $4, \
                        modifie_le = now() WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(a.id)
            .bind(maintenant)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_internat_installation_reservation (id, etablissement_id, campagne_id, eleve_id, jour, debut, \
                    par_user_id, par_l_internat, statut) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,'confirmee')",
        )
        .bind(id)
        .bind(etab)
        .bind(c.id)
        .bind(s.eleve_id)
        .bind(s.jour)
        .bind(s.debut)
        .bind(actor)
        .bind(matches!(qui, Reservant::Internat))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(a) = &ancienne {
            sqlx::query(
                "UPDATE ent_internat_installation_reservation SET remplacee_par = $3 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(a.id)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let par_internat = matches!(qui, Reservant::Internat);
        publier(
            &mut tx,
            etab,
            types::INTERNAT_INSTALLATION_RESERVEE,
            AggregateKind::Internat,
            id,
            Some(s.eleve_id),
            json!({
                "campagne_id": c.id,
                "jour": s.jour.to_string(),
                "debut": s.debut.format("%H:%M").to_string(),
                "deplacement": ancienne.is_some(),
                "par_l_internat": par_internat,
            }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        let ligne = ReservationLigne {
            id,
            campagne_id: c.id,
            eleve_id: s.eleve_id,
            jour: s.jour,
            debut: s.debut,
            par_l_internat: par_internat,
            statut: "confirmee".into(),
        };
        tx.commit().await.map_err(db)?;
        Ok(reservation_dto(
            &ligne,
            c.duree_creneau_min,
            (None, None),
            ancienne.map(|a| a.id),
        ))
    }

    async fn reservation_tx(
        conn: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
    ) -> Result<ReservationLigne, EntDbError> {
        sqlx::query_as::<_, ReservationLigne>(&format!(
            "SELECT {COLONNES_RESERVATION} FROM ent_internat_installation_reservation \
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(|| DomainError::NotFound.into())
    }

    /// INT-224 : annuler une réservation confirmée (famille de l'élève ou responsable de l'internat). Datée, jamais
    /// supprimée.
    pub async fn annuler_installation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        reservation: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<ReservationDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let aujourdhui = jour_local_tx(&mut tx, etab, maintenant).await?;
        let mut r = Self::reservation_tx(&mut tx, etab, reservation).await?;
        // Un compte sans qualité pour l'élève ne distingue pas « existe » de « introuvable ».
        self.reservant_tx(&mut tx, etab, actor, role, r.eleve_id, aujourdhui)
            .await
            .map_err(|_| EntDbError::Domain(DomainError::NotFound))?;
        if r.statut != "confirmee" {
            return Err(conflit("cette réservation est déjà annulée"));
        }
        let c = campagne_tx(&mut tx, etab, r.campagne_id, false).await?;
        sqlx::query(
            "UPDATE ent_internat_installation_reservation SET statut = 'annulee', annule_le = $3, annule_par = $4, \
                    modifie_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(r.id)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        publier(
            &mut tx,
            etab,
            types::INTERNAT_INSTALLATION_ANNULEE,
            AggregateKind::Internat,
            r.id,
            Some(r.eleve_id),
            json!({ "campagne_id": r.campagne_id, "jour": r.jour.to_string() }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        r.statut = "annulee".into();
        Ok(reservation_dto(&r, c.duree_creneau_min, (None, None), None))
    }

    /// INT-223 : fichier `.ics` d'une réservation confirmée (famille de l'élève ou responsable). Aucun nom d'élève
    /// dans le fichier (il circule dans des agendas tiers).
    pub async fn ics_installation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        reservation: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<String, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let aujourdhui = jour_local_tx(&mut tx, etab, maintenant).await?;
        let r = Self::reservation_tx(&mut tx, etab, reservation).await?;
        self.reservant_tx(&mut tx, etab, actor, role, r.eleve_id, aujourdhui)
            .await
            .map_err(|_| EntDbError::Domain(DomainError::NotFound))?;
        if r.statut != "confirmee" {
            return Err(conflit(
                "réservation annulée : aucun rendez-vous à exporter",
            ));
        }
        let c = campagne_tx(&mut tx, etab, r.campagne_id, false).await?;
        let fuseau = structure::fuseau(&mut tx, etab).await?;
        let (debut, fin): (DateTime<Utc>, DateTime<Utc>) = sqlx::query_as(
            "SELECT (($1::date + $2::time) AT TIME ZONE $4), (($1::date + $2::time) AT TIME ZONE $4) + make_interval(mins => $3)",
        )
        .bind(r.jour)
        .bind(r.debut)
        .bind(i32::from(c.duree_creneau_min))
        .bind(fuseau)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let f = |d: DateTime<Utc>| d.format("%Y%m%dT%H%M%SZ").to_string();
        let mut ics = String::new();
        ics.push_str("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//ScolIA//Internat//FR\r\nCALSCALE:GREGORIAN\r\n");
        ics.push_str("METHOD:PUBLISH\r\nBEGIN:VEVENT\r\n");
        ics.push_str(&format!("UID:{}@internat.scolia\r\n", r.id));
        ics.push_str(&format!("DTSTAMP:{}\r\n", f(maintenant)));
        ics.push_str(&format!("DTSTART:{}\r\nDTEND:{}\r\n", f(debut), f(fin)));
        ics.push_str(&format!("SUMMARY:{}\r\n", ics_texte(&c.titre)));
        if let Some(l) = &c.lieu {
            ics.push_str(&format!("LOCATION:{}\r\n", ics_texte(l)));
        }
        ics.push_str("BEGIN:VALARM\r\nTRIGGER:-P1D\r\nACTION:DISPLAY\r\nDESCRIPTION:Installation à l'internat demain\r\nEND:VALARM\r\n");
        ics.push_str("END:VEVENT\r\nEND:VCALENDAR\r\n");
        Ok(ics)
    }

    /// Réservations d'une campagne (confirmées et annulées), lues par le personnel de l'internat.
    pub async fn reservations_installation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        campagne: Uuid,
    ) -> Result<Vec<ReservationDto>, EntDbError> {
        self.exiger_gerer(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = campagne_tx(&mut tx, etab, campagne, false).await?;
        let lignes: Vec<(Uuid, Uuid, Uuid, NaiveDate, NaiveTime, bool, String, Option<Uuid>)> = sqlx::query_as(
            "SELECT r.id, r.campagne_id, r.eleve_id, r.jour, r.debut, r.par_l_internat, r.statut, \
                    (SELECT p.id FROM ent_internat_installation_reservation p \
                      WHERE p.etablissement_id = r.etablissement_id AND p.remplacee_par = r.id) \
               FROM ent_internat_installation_reservation r \
              WHERE r.etablissement_id = $1 AND r.campagne_id = $2 ORDER BY r.jour, r.debut, r.cree_le, r.id",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = lignes
            .iter()
            .map(|l| l.2)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let noms = self.noms_rentree(etab, actor, role, &mut tx, &ids).await?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(
                |(id, campagne_id, eleve_id, jour, debut, par_l_internat, statut, remplace)| {
                    let r = ReservationLigne {
                        id,
                        campagne_id,
                        eleve_id,
                        jour,
                        debut,
                        par_l_internat,
                        statut,
                    };
                    let nom = noms.get(&eleve_id).cloned().unwrap_or((None, None));
                    reservation_dto(&r, c.duree_creneau_min, nom, remplace)
                },
            )
            .collect())
    }

    // ───────────────────────── INT-225 : vœux de cohabitation ─────────────────────────

    /// Remplace les vœux actifs d'un interne pour une année (saisie du responsable, depuis le formulaire de l'élève).
    pub async fn saisir_voeux_cohabitation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &VoeuxSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<VoeuDto>, EntDbError> {
        self.exiger_gerer(etab, actor, role).await?;
        if s.avec.len() > VOEUX_MAX {
            return Err(invalide("trois vœux de cohabitation au plus"));
        }
        let distincts: HashSet<Uuid> = s.avec.iter().copied().collect();
        if distincts.len() != s.avec.len() {
            return Err(invalide("un même élève est demandé deux fois"));
        }
        if distincts.contains(&s.eleve_id) {
            return Err(invalide("un élève ne se demande pas lui-même"));
        }
        self.exiger_eleve_visible(etab, actor, role, s.eleve_id)
            .await?;
        for a in &s.avec {
            self.exiger_eleve_visible(etab, actor, role, *a).await?;
        }
        self.ecrire_voeux(etab, actor, s, maintenant).await
    }

    /// Camarades de classe internes que la famille peut citer dans un vœu (prénom et nom seulement), et ses choix.
    pub async fn voeux_famille_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: Option<Uuid>,
        eleve: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<VoeuxFamilleDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = jour_local_tx(&mut tx, etab, maintenant).await?;
        self.exiger_famille_voeux(&mut tx, etab, actor, role, eleve, jour)
            .await?;
        let annees: Vec<(Uuid, String, bool)> = sqlx::query_as(
            "SELECT id, libelle, courante FROM ent_annee_scolaire \
              WHERE etablissement_id = $1 AND statut <> 'cloturee' ORDER BY date_debut DESC",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let annee = annee
            .or_else(|| annees.iter().find(|a| a.2).or(annees.first()).map(|a| a.0))
            .ok_or_else(|| invalide("aucune année scolaire n'est déclarée"))?;
        let (rentree, _) = annee_tx(&mut tx, etab, annee).await?;
        let camarades = self
            .camarades_voeux_tx(&mut tx, etab, eleve, rentree)
            .await?;
        let choisis: Vec<Uuid> = sqlx::query_scalar(
            "SELECT avec_eleve_id FROM ent_internat_voeu_cohabitation \
              WHERE etablissement_id = $1 AND annee_id = $2 AND eleve_id = $3 AND retire_le IS NULL ORDER BY rang",
        )
        .bind(etab)
        .bind(annee)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(VoeuxFamilleDto {
            camarades,
            choisis,
            annee_id: Some(annee),
            annees: annees
                .into_iter()
                .map(|(id, libelle, courante)| AnneeVoeuxDto {
                    id,
                    libelle,
                    courante,
                })
                .collect(),
        })
    }

    /// La famille (titulaire) ou l'élève majeur saisit les vœux de cohabitation : seuls des camarades de classe
    /// internes, jamais un élève protégé, trois au plus.
    pub async fn saisir_voeux_famille_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &VoeuxSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<VoeuxFamilleDto, EntDbError> {
        if s.avec.len() > VOEUX_MAX {
            return Err(invalide("trois vœux de cohabitation au plus"));
        }
        let distincts: HashSet<Uuid> = s.avec.iter().copied().collect();
        if distincts.len() != s.avec.len() {
            return Err(invalide("un même élève est demandé deux fois"));
        }
        {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let jour = jour_local_tx(&mut tx, etab, maintenant).await?;
            self.exiger_famille_voeux(&mut tx, etab, actor, role, s.eleve_id, jour)
                .await?;
            let (rentree, _) = annee_tx(&mut tx, etab, s.annee_id).await?;
            let permis: HashSet<Uuid> = self
                .camarades_voeux_tx(&mut tx, etab, s.eleve_id, rentree)
                .await?
                .into_iter()
                .map(|c| c.eleve_id)
                .collect();
            if s.avec.iter().any(|a| !permis.contains(a)) {
                return Err(invalide(
                    "un vœu ne peut viser qu'un camarade de classe interne",
                ));
            }
            tx.commit().await.map_err(db)?;
        }
        self.ecrire_voeux(etab, actor, s, maintenant).await?;
        self.voeux_famille_a(etab, actor, role, Some(s.annee_id), s.eleve_id, maintenant)
            .await
    }

    /// Seule la famille de l'enfant (titulaire, mineur) ou l'élève majeur lui-même : jamais le personnel ici.
    async fn exiger_famille_voeux(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
        jour: NaiveDate,
    ) -> Result<(), EntDbError> {
        if !matches!(Role::parse(role), Some(Role::Parent | Role::Eleve)) {
            return Err(EntDbError::Forbidden);
        }
        self.reservant_tx(conn, etab, actor, role, eleve, jour)
            .await
            .map(|_| ())
    }

    /// Camarades de la même classe, internes à la rentrée, hors élèves protégés ; prénom et nom seulement.
    async fn camarades_voeux_tx(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        eleve: Uuid,
        rentree: NaiveDate,
    ) -> Result<Vec<CamaradeVoeuDto>, EntDbError> {
        let l: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT c.id, c.prenom, c.nom FROM ent_eleve c \
              WHERE c.etablissement_id = $1 AND c.id <> $2 AND c.classe_id IS NOT NULL \
                AND c.classe_id = (SELECT classe_id FROM ent_eleve WHERE etablissement_id = $1 AND id = $2) \
              ORDER BY c.nom, c.prenom, c.id",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = l.iter().map(|(i, _, _)| *i).collect();
        let proteges = self.eleves_proteges_parmi(etab, &ids).await?;
        let mut out = Vec::new();
        for (id, prenom, nom) in l {
            if proteges.contains(&id) || !interne_a_tx(conn, etab, id, rentree).await? {
                continue;
            }
            out.push(CamaradeVoeuDto {
                eleve_id: id,
                prenom,
                nom,
            });
        }
        Ok(out)
    }

    async fn ecrire_voeux(
        &self,
        etab: Uuid,
        actor: Uuid,
        s: &VoeuxSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<VoeuDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (rentree, _) = annee_tx(&mut tx, etab, s.annee_id).await?;
        eleve_existe_tx(&mut tx, etab, s.eleve_id).await?;
        if !interne_a_tx(&mut tx, etab, s.eleve_id, rentree).await? {
            return Err(conflit(
                "l'élève n'est pas inscrit interne pour cette année",
            ));
        }
        for a in &s.avec {
            eleve_existe_tx(&mut tx, etab, *a).await?;
            if !interne_a_tx(&mut tx, etab, *a, rentree).await? {
                return Err(conflit(
                    "un élève demandé n'est pas inscrit interne pour cette année",
                ));
            }
        }
        sqlx::query(
            "UPDATE ent_internat_voeu_cohabitation SET retire_le = $4, retire_par = $5 \
              WHERE etablissement_id = $1 AND annee_id = $2 AND eleve_id = $3 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(s.annee_id)
        .bind(s.eleve_id)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (i, a) in s.avec.iter().enumerate() {
            sqlx::query(
                "INSERT INTO ent_internat_voeu_cohabitation (id, etablissement_id, annee_id, eleve_id, avec_eleve_id, rang, saisi_par) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(s.annee_id)
            .bind(s.eleve_id)
            .bind(*a)
            .bind((i + 1) as i16)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let v = voeux_tx(&mut tx, etab, s.annee_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v.into_iter().filter(|x| x.eleve_id == s.eleve_id).collect())
    }

    /// Vœux actifs d'une année, avec leur réciprocité (lus du seul responsable de l'internat ; lecture journalisée).
    pub async fn voeux_cohabitation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<Vec<VoeuDto>, EntDbError> {
        self.exiger_gerer(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_tx(&mut tx, etab, annee).await?;
        let v = voeux_tx(&mut tx, etab, annee).await?;
        tx.commit().await.map_err(db)?;
        self.journaliser_lecture_internat(
            etab,
            actor,
            None,
            "voeux_cohabitation_lus",
            "Vœux de cohabitation consultés",
        )
        .await?;
        Ok(v)
    }

    // ───────────────────────── Séparations demandées ─────────────────────────

    /// Demande que deux élèves ne partagent pas de chambre à la répartition d'une année (sans motif).
    pub async fn demander_separation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &SeparationSaisieDto,
    ) -> Result<SeparationDto, EntDbError> {
        self.exiger_gerer(etab, actor, role).await?;
        if s.eleve_a_id == s.eleve_b_id {
            return Err(invalide("deux élèves distincts requis"));
        }
        self.exiger_eleve_visible(etab, actor, role, s.eleve_a_id)
            .await?;
        self.exiger_eleve_visible(etab, actor, role, s.eleve_b_id)
            .await?;
        let (a, b) = if s.eleve_a_id < s.eleve_b_id {
            (s.eleve_a_id, s.eleve_b_id)
        } else {
            (s.eleve_b_id, s.eleve_a_id)
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_tx(&mut tx, etab, s.annee_id).await?;
        eleve_existe_tx(&mut tx, etab, a).await?;
        eleve_existe_tx(&mut tx, etab, b).await?;
        let existante: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_internat_separation_rentree \
              WHERE etablissement_id = $1 AND annee_id = $2 AND eleve_a_id = $3 AND eleve_b_id = $4 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(s.annee_id)
        .bind(a)
        .bind(b)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let id = match existante {
            Some(id) => id,
            None => {
                let id = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO ent_internat_separation_rentree (id, etablissement_id, annee_id, eleve_a_id, eleve_b_id, saisi_par) \
                     VALUES ($1,$2,$3,$4,$5,$6)",
                )
                .bind(id)
                .bind(etab)
                .bind(s.annee_id)
                .bind(a)
                .bind(b)
                .bind(actor)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                id
            }
        };
        tx.commit().await.map_err(db)?;
        Ok(SeparationDto {
            id,
            eleve_a_id: a,
            eleve_b_id: b,
        })
    }

    pub async fn separations_rentree_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<Vec<SeparationDto>, EntDbError> {
        self.exiger_gerer(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, eleve_a_id, eleve_b_id FROM ent_internat_separation_rentree \
              WHERE etablissement_id = $1 AND annee_id = $2 AND retire_le IS NULL ORDER BY eleve_a_id, eleve_b_id",
        )
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, a, b)| SeparationDto {
                id,
                eleve_a_id: a,
                eleve_b_id: b,
            })
            .collect())
    }

    pub async fn retirer_separation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.exiger_gerer(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_internat_separation_rentree SET retire_le = $3, retire_par = $4 \
              WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(DomainError::NotFound.into());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

async fn voeux_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
) -> Result<Vec<VoeuDto>, EntDbError> {
    let l: Vec<(Uuid, Uuid, i16, bool)> = sqlx::query_as(
        "SELECT v.eleve_id, v.avec_eleve_id, v.rang, EXISTS (SELECT 1 FROM ent_internat_voeu_cohabitation w \
                 WHERE w.etablissement_id = v.etablissement_id AND w.annee_id = v.annee_id AND w.retire_le IS NULL \
                   AND w.eleve_id = v.avec_eleve_id AND w.avec_eleve_id = v.eleve_id) \
           FROM ent_internat_voeu_cohabitation v \
          WHERE v.etablissement_id = $1 AND v.annee_id = $2 AND v.retire_le IS NULL ORDER BY v.eleve_id, v.rang",
    )
    .bind(etab)
    .bind(annee)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(eleve_id, avec_eleve_id, rang, mutuel)| VoeuDto {
            eleve_id,
            avec_eleve_id,
            rang,
            mutuel,
        })
        .collect())
}

// ───────────────────────── Répartition proposée (INT-108) ─────────────────────────

/// Un interne à loger, pour le solveur.
#[derive(Clone, Debug)]
pub(crate) struct ACandidat {
    pub(crate) id: Uuid,
    pub(crate) public: Option<PublicChambre>,
    pub(crate) niveau: Option<String>,
    pub(crate) pmr: bool,
}

/// Une chambre disponible à la rentrée, pour le solveur.
#[derive(Clone, Debug)]
pub(crate) struct AChambre {
    pub(crate) id: Uuid,
    pub(crate) code: String,
    pub(crate) public: PublicChambre,
    pub(crate) pmr: bool,
    pub(crate) ordre: (i16, String),
    /// Lits libres à la rentrée `(id, numéro)`, par numéro croissant.
    pub(crate) lits_libres: Vec<(Uuid, i16)>,
    /// Occupants déjà là à la rentrée, avec leur niveau.
    pub(crate) occupants: Vec<(Uuid, Option<String>)>,
}

/// Entrée complète du solveur (pure : aucun accès à la base).
#[derive(Clone, Debug, Default)]
pub(crate) struct EntreeRepartition {
    pub(crate) candidats: Vec<ACandidat>,
    pub(crate) chambres: Vec<AChambre>,
    /// Paires à ne jamais réunir (interdictions de contact sans dérogation, séparations demandées), normalisées.
    pub(crate) incompatibles: HashSet<(Uuid, Uuid)>,
    /// Dérogations au public de la chambre `(élève, chambre)`.
    pub(crate) derogations_public: HashSet<(Uuid, Uuid)>,
    /// Vœux `(élève, avec, rang)`.
    pub(crate) voeux: Vec<(Uuid, Uuid, i16)>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Placement {
    pub(crate) eleve: Uuid,
    pub(crate) chambre: Uuid,
    pub(crate) lit: (Uuid, i16),
    pub(crate) raisons: Vec<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct SortieRepartition {
    pub(crate) placements: Vec<Placement>,
    pub(crate) non_places: Vec<(Uuid, &'static str)>,
    pub(crate) voeux_mutuels: i64,
    pub(crate) voeux_mutuels_satisfaits: i64,
}

fn paire(a: Uuid, b: Uuid) -> (Uuid, Uuid) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

/// Solveur déterministe de la répartition de rentrée. Contraintes dures : public de la chambre (sauf dérogation),
/// accessibilité, paires incompatibles, lits libres. Souples : vœux mutuels (la paire est logée ensemble si une chambre
/// le permet), même niveau, remplir une chambre entamée avant d'en ouvrir une autre, garder les chambres accessibles
/// pour ceux qui en ont besoin. Ordre total sur toutes les égalités (identifiants) : même entrée, même sortie.
pub(crate) fn repartir(e: &EntreeRepartition) -> SortieRepartition {
    let mut chambres = e.chambres.clone();
    chambres.sort_by(|a, b| {
        a.ordre
            .cmp(&b.ordre)
            .then(a.code.cmp(&b.code))
            .then(a.id.cmp(&b.id))
    });
    let par_id: BTreeMap<Uuid, &ACandidat> = e.candidats.iter().map(|c| (c.id, c)).collect();
    let incompatible = |a: Uuid, b: Uuid| e.incompatibles.contains(&paire(a, b));

    // Vœux mutuels : paires dont chacun a demandé l'autre ; meilleur rang cumulé d'abord.
    let demandes: HashMap<(Uuid, Uuid), i16> =
        e.voeux.iter().map(|(a, b, r)| ((*a, *b), *r)).collect();
    let mut mutuelles: Vec<(i16, Uuid, Uuid)> = Vec::new();
    for ((a, b), r) in &demandes {
        if a < b {
            if let Some(r2) = demandes.get(&(*b, *a)) {
                if par_id.contains_key(a) && par_id.contains_key(b) {
                    mutuelles.push((r + r2, *a, *b));
                }
            }
        }
    }
    mutuelles.sort();
    let voeux_mutuels = mutuelles.len() as i64;
    let mut en_paire: HashSet<Uuid> = HashSet::new();
    let mut unites: Vec<Vec<Uuid>> = Vec::new();
    for (_, a, b) in &mutuelles {
        let (ca, cb) = (par_id[a], par_id[b]);
        if en_paire.contains(a)
            || en_paire.contains(b)
            || ca.public.is_none()
            || ca.public != cb.public
            || incompatible(*a, *b)
        {
            continue;
        }
        en_paire.insert(*a);
        en_paire.insert(*b);
        unites.push(vec![*a, *b]);
    }
    for c in par_id.values() {
        if !en_paire.contains(&c.id) {
            unites.push(vec![c.id]);
        }
    }
    // Ordre de traitement : besoin d'accessibilité, paires, niveau, identifiant.
    let cle = |u: &Vec<Uuid>| {
        let pmr = u.iter().any(|i| par_id[i].pmr);
        let niveau = par_id[&u[0]].niveau.clone().unwrap_or_default();
        (!pmr, u.len() == 1, niveau, u[0])
    };
    unites.sort_by_key(cle);

    let mut sortie = SortieRepartition {
        voeux_mutuels,
        ..Default::default()
    };
    let mut file: std::collections::VecDeque<Vec<Uuid>> = unites.into();
    while let Some(u) = file.pop_front() {
        let membres: Vec<&ACandidat> = u.iter().map(|i| par_id[i]).collect();
        if membres.iter().any(|m| m.public.is_none()) {
            for m in &membres {
                sortie.non_places.push((m.id, "sexe_inconnu"));
            }
            continue;
        }
        let pmr = membres.iter().any(|m| m.pmr);
        let compatible = |ch: &AChambre| {
            membres.iter().all(|m| {
                m.public == Some(ch.public) || e.derogations_public.contains(&(m.id, ch.id))
            }) && (!pmr || ch.pmr)
                && membres
                    .iter()
                    .all(|m| ch.occupants.iter().all(|(o, _)| !incompatible(m.id, *o)))
        };
        // Clé de choix : même niveau (fort), chambre entamée, chambre accessible gardée pour ceux qui en ont besoin,
        // moins de lits restants ; à égalité, la première chambre dans l'ordre (zone, code, identifiant).
        let mut meilleur: Option<(usize, (i64, i64, bool, i64))> = None;
        let mut une_compatible = false;
        for (i, ch) in chambres.iter().enumerate() {
            if !compatible(ch) {
                continue;
            }
            une_compatible = true;
            if ch.lits_libres.len() < membres.len() {
                continue;
            }
            let meme_niveau = ch
                .occupants
                .iter()
                .filter(|(_, n)| n.is_some() && membres.iter().any(|m| m.niveau == *n))
                .count() as i64;
            let entamee = i64::from(!ch.occupants.is_empty());
            let reste = (ch.lits_libres.len() - membres.len()) as i64;
            let cle = (meme_niveau, entamee, !(ch.pmr && !pmr), -reste);
            if meilleur.as_ref().is_none_or(|(_, m)| cle > *m) {
                meilleur = Some((i, cle));
            }
        }
        match meilleur {
            Some((i, _)) => {
                let ch = &mut chambres[i];
                let meme_niveau = ch
                    .occupants
                    .iter()
                    .any(|(_, n)| n.is_some() && membres.iter().any(|m| m.niveau == *n));
                for m in &membres {
                    let lit = ch.lits_libres.remove(0);
                    let mut raisons = vec!["public"];
                    if u.len() == 2 {
                        raisons.push("voeu_mutuel");
                    }
                    if meme_niveau
                        || (u.len() == 2
                            && membres[0].niveau.is_some()
                            && membres[0].niveau == membres[1].niveau)
                    {
                        raisons.push("meme_niveau");
                    }
                    if m.pmr {
                        raisons.push("accessibilite");
                    }
                    sortie.placements.push(Placement {
                        eleve: m.id,
                        chambre: ch.id,
                        lit,
                        raisons,
                    });
                }
                for m in &membres {
                    ch.occupants.push((m.id, m.niveau.clone()));
                }
                if u.len() == 2 {
                    sortie.voeux_mutuels_satisfaits += 1;
                }
            }
            None if u.len() == 2 => {
                // La paire ne tient nulle part ensemble : chacun est logé seul, à son tour.
                file.push_front(vec![u[1]]);
                file.push_front(vec![u[0]]);
            }
            None => {
                let raison = if une_compatible {
                    "capacite_epuisee"
                } else {
                    "aucune_chambre_compatible"
                };
                sortie.non_places.push((u[0], raison));
            }
        }
    }
    sortie
}

impl PgEnt {
    /// Rassemble l'entrée du solveur depuis la base, à la date de rentrée de l'année.
    async fn entree_repartition_tx(
        conn: &mut PgConnection,
        etab: Uuid,
        annee: Uuid,
        rentree: NaiveDate,
        besoin_pmr: &HashSet<Uuid>,
    ) -> Result<EntreeRepartition, EntDbError> {
        let loges = loges_a_tx(conn, etab, rentree).await?;
        let internes = internes_a_tx(conn, etab, rentree).await?;
        let a_loger: Vec<Uuid> = internes
            .into_iter()
            .filter(|i| !loges.contains_key(i))
            .collect();
        let infos: Vec<(Uuid, Option<String>, Option<String>)> =
            sqlx::query_as("SELECT id, sexe, classe FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2) ORDER BY id")
                .bind(etab)
                .bind(&a_loger)
                .fetch_all(&mut *conn)
                .await
                .map_err(db)?;
        let candidats = infos
            .into_iter()
            .map(|(id, sexe, classe)| ACandidat {
                id,
                public: sexe.as_deref().and_then(PublicChambre::pour_sexe),
                niveau: classe.filter(|c| !c.trim().is_empty()),
                pmr: besoin_pmr.contains(&id),
            })
            .collect();
        // Chambres actives, non fermées à la rentrée, zone ouverte, public posé.
        let ch: Vec<(Uuid, String, String, bool, i16)> = sqlx::query_as(
            "SELECT c.id, c.code, c.public, c.accessible_pmr, COALESCE(z.ordre, 0)::smallint FROM ent_internat_chambre c \
               LEFT JOIN ent_internat_zone z ON z.etablissement_id = c.etablissement_id AND z.id = c.zone_id \
              WHERE c.etablissement_id = $1 AND c.actif AND c.etat <> 'retiree' AND c.public IS NOT NULL \
                AND NOT (c.ferme_du IS NOT NULL AND c.ferme_du <= $2 AND (c.ferme_au IS NULL OR c.ferme_au >= $2)) \
                AND NOT (z.ferme_du IS NOT NULL AND z.ferme_du <= $2 AND (z.ferme_au IS NULL OR z.ferme_au >= $2)) \
                AND NOT (c.etat = 'fermee' AND c.ferme_du IS NULL) \
              ORDER BY c.id",
        )
        .bind(etab)
        .bind(rentree)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let lits: Vec<(Uuid, Uuid, i16)> = sqlx::query_as(
            "SELECT l.chambre_id, l.id, l.numero FROM ent_internat_lit l \
              WHERE l.etablissement_id = $1 \
                AND NOT (l.neutralise_du IS NOT NULL AND l.neutralise_du <= $2 AND (l.neutralise_au IS NULL OR l.neutralise_au >= $2)) \
                AND NOT EXISTS (SELECT 1 FROM ent_internat_affectation x \
                                 WHERE x.etablissement_id = l.etablissement_id AND x.lit_id = l.id \
                                   AND (x.fin IS NULL OR x.fin >= $2)) \
              ORDER BY l.chambre_id, l.numero",
        )
        .bind(etab)
        .bind(rentree)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        // Capacité de la chambre (affectations héritées sans lit comprises) : jamais plus de places que `capacite`.
        let occupes: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT chambre_id, count(*)::bigint FROM ent_internat_affectation \
              WHERE etablissement_id = $1 AND debut <= $2 AND (fin IS NULL OR fin >= $2) GROUP BY chambre_id",
        )
        .bind(etab)
        .bind(rentree)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let capacites: HashMap<Uuid, i16> = sqlx::query_as::<_, (Uuid, i16)>(
            "SELECT id, capacite FROM ent_internat_chambre WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let occupes: HashMap<Uuid, i64> = occupes.into_iter().collect();
        let niveaux: HashMap<Uuid, Option<String>> = {
            let ids: Vec<Uuid> = loges.keys().copied().collect();
            sqlx::query_as::<_, (Uuid, Option<String>)>(
                "SELECT id, classe FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)",
            )
            .bind(etab)
            .bind(&ids)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?
            .into_iter()
            .collect()
        };
        let mut chambres = Vec::new();
        for (id, code, public, pmr, ordre) in ch {
            let Some(public) = PublicChambre::parse(&public) else {
                continue;
            };
            let mut libres: Vec<(Uuid, i16)> = lits
                .iter()
                .filter(|(c, _, _)| *c == id)
                .map(|(_, l, n)| (*l, *n))
                .collect();
            let reste = (i64::from(capacites.get(&id).copied().unwrap_or(0))
                - occupes.get(&id).copied().unwrap_or(0))
            .max(0);
            libres.truncate(usize::try_from(reste).unwrap_or(0));
            let mut occupants: Vec<(Uuid, Option<String>)> = loges
                .iter()
                .filter(|(_, (c, _, _, _))| *c == id)
                .map(|(e, _)| (*e, niveaux.get(e).cloned().flatten()))
                .collect();
            occupants.sort();
            chambres.push(AChambre {
                id,
                code: code.clone(),
                public,
                pmr,
                ordre: (ordre, code),
                lits_libres: libres,
                occupants,
            });
        }
        let mut incompatibles: HashSet<(Uuid, Uuid)> = HashSet::new();
        let interdits: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT i.eleve_a_id, i.eleve_b_id FROM ent_internat_interdiction_contact i \
              WHERE i.etablissement_id = $1 AND (i.au IS NULL OR i.au >= $2) \
                AND NOT EXISTS (SELECT 1 FROM ent_internat_derogation g \
                                 WHERE g.etablissement_id = i.etablissement_id AND g.nature = 'interdiction_contact' \
                                   AND ((g.eleve_id = i.eleve_a_id AND g.avec_eleve_id = i.eleve_b_id) \
                                     OR (g.eleve_id = i.eleve_b_id AND g.avec_eleve_id = i.eleve_a_id)) \
                                   AND g.du <= $2 AND (g.au IS NULL OR g.au >= $2))",
        )
        .bind(etab)
        .bind(rentree)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let separes: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT eleve_a_id, eleve_b_id FROM ent_internat_separation_rentree \
              WHERE etablissement_id = $1 AND annee_id = $2 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        for (a, b) in interdits.into_iter().chain(separes) {
            incompatibles.insert(paire(a, b));
        }
        let derogations_public: HashSet<(Uuid, Uuid)> = sqlx::query_as::<_, (Uuid, Uuid)>(
            "SELECT eleve_id, chambre_id FROM ent_internat_derogation \
              WHERE etablissement_id = $1 AND nature = 'public_chambre' AND du <= $2 AND (au IS NULL OR au >= $2)",
        )
        .bind(etab)
        .bind(rentree)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let voeux: Vec<(Uuid, Uuid, i16)> = sqlx::query_as(
            "SELECT eleve_id, avec_eleve_id, rang FROM ent_internat_voeu_cohabitation \
              WHERE etablissement_id = $1 AND annee_id = $2 AND retire_le IS NULL ORDER BY eleve_id, rang",
        )
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        Ok(EntreeRepartition {
            candidats,
            chambres,
            incompatibles,
            derogations_public,
            voeux,
        })
    }

    /// INT-108 : répartition proposée pour la rentrée d'une année (calcul, aucune écriture).
    pub async fn repartition_proposee_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        d: &RepartitionDemandeDto,
    ) -> Result<RepartitionDto, EntDbError> {
        self.exiger_gerer(etab, actor, role).await?;
        let besoin: HashSet<Uuid> = d.besoin_accessibilite.iter().copied().collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (rentree, _) = annee_tx(&mut tx, etab, d.annee_id).await?;
        let entree =
            Self::entree_repartition_tx(&mut tx, etab, d.annee_id, rentree, &besoin).await?;
        let sortie = repartir(&entree);
        let ids: Vec<Uuid> = entree.candidats.iter().map(|c| c.id).collect();
        let noms = self.noms_rentree(etab, actor, role, &mut tx, &ids).await?;
        tx.commit().await.map_err(db)?;
        let niveau: HashMap<Uuid, Option<String>> = entree
            .candidats
            .iter()
            .map(|c| (c.id, c.niveau.clone()))
            .collect();
        let mut chambres = Vec::new();
        for ch in &entree.chambres {
            let places: Vec<PlaceProposeeDto> = sortie
                .placements
                .iter()
                .filter(|p| p.chambre == ch.id)
                .map(|p| {
                    let (nom, prenom) = noms.get(&p.eleve).cloned().unwrap_or((None, None));
                    PlaceProposeeDto {
                        eleve_id: p.eleve,
                        nom,
                        prenom,
                        niveau: niveau.get(&p.eleve).cloned().flatten(),
                        lit_id: p.lit.0,
                        lit_numero: p.lit.1,
                        raisons: p.raisons.iter().map(|r| r.to_string()).collect(),
                    }
                })
                .collect();
            if places.is_empty() {
                continue;
            }
            chambres.push(ChambreProposeeDto {
                chambre_id: ch.id,
                chambre_code: ch.code.clone(),
                public: ch.public.as_str().to_string(),
                accessible_pmr: ch.pmr,
                deja_occupes: ch.occupants.len() as i64,
                places,
            });
        }
        chambres.sort_by(|a, b| {
            a.chambre_code
                .cmp(&b.chambre_code)
                .then(a.chambre_id.cmp(&b.chambre_id))
        });
        let non_places = sortie
            .non_places
            .iter()
            .map(|(e, r)| {
                let (nom, prenom) = noms.get(e).cloned().unwrap_or((None, None));
                NonPlaceDto {
                    eleve_id: *e,
                    nom,
                    prenom,
                    raison: r.to_string(),
                }
            })
            .collect();
        Ok(RepartitionDto {
            annee_id: d.annee_id,
            rentree,
            chambres,
            non_places,
            voeux_mutuels_satisfaits: sortie.voeux_mutuels_satisfaits,
            voeux_mutuels: sortie.voeux_mutuels,
        })
    }

    /// INT-108 : accepte les places d'une chambre (tout ou rien). Chaque place est revérifiée par l'affectation commune
    /// (régime à la rentrée, public, dérogations, interdictions de contact, lit libre, verrou de la chambre) et contre
    /// les séparations demandées pour l'année ; motif `rentree`, début à la date de rentrée.
    pub async fn accepter_chambre_repartition_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        chambre: Uuid,
        s: &AcceptationChambreDto,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<AffectationRentreeDto>, EntDbError> {
        self.exiger_gerer(etab, actor, role).await?;
        if s.places.is_empty() || s.places.len() > 8 {
            return Err(invalide("de 1 à 8 places par chambre"));
        }
        let eleves: HashSet<Uuid> = s.places.iter().map(|p| p.eleve_id).collect();
        let lits: HashSet<Uuid> = s.places.iter().map(|p| p.lit_id).collect();
        if eleves.len() != s.places.len() || lits.len() != s.places.len() {
            return Err(invalide("un élève ou un lit apparaît deux fois"));
        }
        for p in &s.places {
            self.exiger_eleve_visible(etab, actor, role, p.eleve_id)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (rentree, _) = annee_tx(&mut tx, etab, s.annee_id).await?;
        // Contre-revue M2 : une place de rentrée ne s'accepte pas après la rentrée (affectation rétroactive).
        if rentree < jour_local_tx(&mut tx, etab, maintenant).await? {
            return Err(conflit(
                "la rentrée de cette année est passée : affectez avec la date réelle d'arrivée",
            ));
        }
        let mut out = Vec::new();
        for p in &s.places {
            // Séparations demandées : avec les occupants à la rentrée et avec les autres places acceptées.
            let autres: Vec<Uuid> = eleves
                .iter()
                .copied()
                .filter(|e| *e != p.eleve_id)
                .collect();
            let separe = separation_dans_chambre_tx(
                &mut tx, etab, s.annee_id, p.eleve_id, chambre, rentree, &autres,
            )
            .await?;
            if separe {
                return Err(conflit("une séparation est demandée entre deux élèves de cette chambre pour cette année"));
            }
            let a = affecter_tx(
                &mut tx,
                &DemandeAffectation {
                    etablissement_id: etab,
                    eleve_id: p.eleve_id,
                    chambre_id: chambre,
                    lit_id: Some(p.lit_id),
                    lit_libelle: None,
                    debut: rentree,
                    actor_user_id: actor,
                    motif_code: Some(MOTIF_RENTREE.into()),
                    besoin_accessibilite: p.besoin_accessibilite,
                },
            )
            .await?;
            out.push(affectation_rentree_dto(&a));
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    // ───────────────────────── INT-226 : reconduction des réinscrits ─────────────────────────

    /// Dernière affectation d'un élève commencée avant la rentrée et encore active l'année qui la précède.
    async fn affectation_precedente_tx(
        conn: &mut PgConnection,
        etab: Uuid,
        eleve: Uuid,
        rentree: NaiveDate,
    ) -> Result<Option<(Uuid, Uuid, Option<Uuid>, Option<NaiveDate>)>, EntDbError> {
        sqlx::query_as(
            "SELECT id, chambre_id, lit_id, fin FROM ent_internat_affectation \
              WHERE etablissement_id = $1 AND eleve_id = $2 AND debut < $3 \
                AND (fin IS NULL OR (fin < $3 AND fin >= $3 - 365)) \
              ORDER BY debut DESC, id LIMIT 1",
        )
        .bind(etab)
        .bind(eleve)
        .bind(rentree)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)
    }

    /// Réinscrits internes de l'année qui ont eu un lit l'année précédente et n'en ont pas encore à la rentrée (une
    /// affectation encore ouverte, d'avant la clôture, compte comme « à reconduire » : elle sera close la veille).
    pub async fn reconductibles_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<Vec<ReconductibleDto>, EntDbError> {
        self.exiger_gerer(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (rentree, _) = annee_tx(&mut tx, etab, annee).await?;
        let internes = internes_a_tx(&mut tx, etab, rentree).await?;
        let mut out = Vec::new();
        let mut ids = Vec::new();
        for e in internes {
            // Déjà logé à la rentrée par une affectation qui commence à la rentrée ou après : rien à reconduire.
            let deja: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_internat_affectation WHERE etablissement_id = $1 AND eleve_id = $2 \
                                  AND debut >= $3)",
            )
            .bind(etab)
            .bind(e)
            .bind(rentree)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if deja {
                continue;
            }
            let Some((aff, chambre, lit, _fin)) =
                Self::affectation_precedente_tx(&mut tx, etab, e, rentree).await?
            else {
                continue;
            };
            let (code, numero, libre): (String, Option<i16>, bool) = sqlx::query_as(
                "SELECT c.code, l.numero, \
                        (l.id IS NULL OR ( \
                           NOT (l.neutralise_du IS NOT NULL AND l.neutralise_du <= $4 AND (l.neutralise_au IS NULL OR l.neutralise_au >= $4)) \
                           AND NOT EXISTS (SELECT 1 FROM ent_internat_affectation x \
                                            WHERE x.etablissement_id = l.etablissement_id AND x.lit_id = l.id AND x.id <> $5 \
                                              AND (x.fin IS NULL OR x.fin >= $4)))) \
                   FROM ent_internat_chambre c \
                   LEFT JOIN ent_internat_lit l ON l.etablissement_id = c.etablissement_id AND l.id = $3 \
                  WHERE c.etablissement_id = $1 AND c.id = $2",
            )
            .bind(etab)
            .bind(chambre)
            .bind(lit)
            .bind(rentree)
            .bind(aff)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            ids.push(e);
            out.push(ReconductibleDto {
                eleve_id: e,
                nom: None,
                prenom: None,
                chambre_id: chambre,
                chambre_code: code,
                lit_id: lit,
                lit_numero: numero,
                lit_libre: libre,
            });
        }
        let noms = self.noms_rentree(etab, actor, role, &mut tx, &ids).await?;
        tx.commit().await.map_err(db)?;
        for r in &mut out {
            if let Some((n, p)) = noms.get(&r.eleve_id) {
                r.nom.clone_from(n);
                r.prenom.clone_from(p);
            }
        }
        out.sort_by(|a, b| {
            a.chambre_code
                .cmp(&b.chambre_code)
                .then(a.lit_numero.cmp(&b.lit_numero))
                .then(a.eleve_id.cmp(&b.eleve_id))
        });
        Ok(out)
    }

    /// INT-226 : reconduit, sur confirmation explicite, le lit d'un réinscrit interne à la rentrée de l'année (CIT-43).
    /// Une affectation encore ouverte (avant la clôture) est close la veille de la rentrée dans la même transaction.
    pub async fn reconduire_affectation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &ReconductionSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<AffectationRentreeDto, EntDbError> {
        self.exiger_gerer(etab, actor, role).await?;
        if !s.confirmer {
            return Err(invalide(
                "reconduction à confirmer explicitement (aucune reconduction tacite)",
            ));
        }
        self.exiger_eleve_visible(etab, actor, role, s.eleve_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (rentree, _) = annee_tx(&mut tx, etab, s.annee_id).await?;
        // Contre-revue M2 : une place de rentrée ne s'accepte pas après la rentrée (affectation rétroactive).
        if rentree < jour_local_tx(&mut tx, etab, maintenant).await? {
            return Err(conflit(
                "la rentrée de cette année est passée : affectez avec la date réelle d'arrivée",
            ));
        }
        eleve_existe_tx(&mut tx, etab, s.eleve_id).await?;
        let (aff, chambre, lit, fin) =
            Self::affectation_precedente_tx(&mut tx, etab, s.eleve_id, rentree)
                .await?
                .ok_or_else(|| {
                    conflit("aucun lit de l'année précédente à reconduire pour cet élève")
                })?;
        if fin.is_none() {
            let mut a = crate::internat_repo::get_affectation_ouverte_tx(&mut tx, etab, s.eleve_id)
                .await?
                .ok_or(DomainError::InternatAffectationInvalide)?;
            if a.id != aff {
                return Err(DomainError::InternatAffectationInvalide.into());
            }
            a.fin = Some(rentree - Duration::days(1));
            update_affectation_fin_tx(&mut tx, &a).await?;
            publier(
                &mut tx,
                etab,
                types::INTERNAT_AFFECTATION,
                AggregateKind::Internat,
                a.id,
                Some(s.eleve_id),
                json!({ "fin": a.fin.map(|f| f.to_string()), "cloture": true, "motif": "fin_annee" }),
                Some(actor),
                Causalite::default(),
            )
            .await?;
        }
        // Contre-revue E2 : la séparation demandée vaut aussi pour le « même lit » (deux anciens voisins de chambre).
        if separation_dans_chambre_tx(&mut tx, etab, s.annee_id, s.eleve_id, chambre, rentree, &[])
            .await?
        {
            return Err(conflit(
                "une séparation est demandée avec un élève de cette chambre pour cette année",
            ));
        }
        let a = affecter_tx(
            &mut tx,
            &DemandeAffectation {
                etablissement_id: etab,
                eleve_id: s.eleve_id,
                chambre_id: chambre,
                lit_id: lit,
                lit_libelle: None,
                debut: rentree,
                actor_user_id: actor,
                motif_code: Some(MOTIF_RENTREE.into()),
                besoin_accessibilite: s.besoin_accessibilite,
            },
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(affectation_rentree_dto(&a))
    }

    // ───────────────────────── INT-109 : capacité réelle ─────────────────────────

    /// Port `internat::capacite` (pour le socle 3, R-I15) : lits actifs, occupés et libres à une date, par unité
    /// (`filles`, `garcons`, `pmr` : chambres accessibles, comptées aussi dans leur public). Le socle 3 ne compte
    /// jamais une place sans lit réel.
    pub(crate) async fn capacite_internat_tx(
        conn: &mut PgConnection,
        etab: Uuid,
        date: NaiveDate,
    ) -> Result<CapaciteDto, EntDbError> {
        let lignes: Vec<(String, bool, i64, i64)> = sqlx::query_as(
            // Compté comme la répartition (contre-revue M1) : par chambre, occupés = max(lits occupés, affectations
            // couvrant la date, y compris héritées sans lit), plafonné aux lits actifs ; chambre fermée sans dates exclue.
            "SELECT public, accessible_pmr, sum(actifs)::bigint, sum(LEAST(actifs, GREATEST(sur_lit, dans_chambre)))::bigint \
               FROM (SELECT c.public, c.accessible_pmr, count(l.id) AS actifs, \
                            count(l.id) FILTER (WHERE EXISTS (SELECT 1 FROM ent_internat_affectation x \
                                 WHERE x.etablissement_id = l.etablissement_id AND x.lit_id = l.id \
                                   AND x.debut <= $2 AND (x.fin IS NULL OR x.fin >= $2))) AS sur_lit, \
                            (SELECT count(*) FROM ent_internat_affectation y \
                              WHERE y.etablissement_id = c.etablissement_id AND y.chambre_id = c.id \
                                AND y.debut <= $2 AND (y.fin IS NULL OR y.fin >= $2)) AS dans_chambre \
                       FROM ent_internat_chambre c \
                       JOIN ent_internat_lit l ON l.etablissement_id = c.etablissement_id AND l.chambre_id = c.id \
                       LEFT JOIN ent_internat_zone z ON z.etablissement_id = c.etablissement_id AND z.id = c.zone_id \
                      WHERE c.etablissement_id = $1 AND c.actif AND c.etat <> 'retiree' AND c.public IS NOT NULL \
                        AND NOT (c.etat = 'fermee' AND c.ferme_du IS NULL) \
                        AND NOT (c.ferme_du IS NOT NULL AND c.ferme_du <= $2 AND (c.ferme_au IS NULL OR c.ferme_au >= $2)) \
                        AND NOT (z.ferme_du IS NOT NULL AND z.ferme_du <= $2 AND (z.ferme_au IS NULL OR z.ferme_au >= $2)) \
                        AND NOT (l.neutralise_du IS NOT NULL AND l.neutralise_du <= $2 AND (l.neutralise_au IS NULL OR l.neutralise_au >= $2)) \
                      GROUP BY c.etablissement_id, c.id, c.public, c.accessible_pmr) t \
              GROUP BY public, accessible_pmr",
        )
        .bind(etab)
        .bind(date)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let mut unites: BTreeMap<&'static str, (i64, i64)> =
            [("filles", (0, 0)), ("garcons", (0, 0)), ("pmr", (0, 0))]
                .into_iter()
                .collect();
        for (public, pmr, actifs, occupes) in lignes {
            let cle = match PublicChambre::parse(&public) {
                Some(PublicChambre::Filles) => "filles",
                Some(PublicChambre::Garcons) => "garcons",
                None => continue,
            };
            let u = unites.entry(cle).or_default();
            u.0 += actifs;
            u.1 += occupes;
            if pmr {
                let p = unites.entry("pmr").or_default();
                p.0 += actifs;
                p.1 += occupes;
            }
        }
        Ok(CapaciteDto {
            date,
            unites: ["filles", "garcons", "pmr"]
                .into_iter()
                .map(|k| {
                    let (a, o) = unites[k];
                    CapaciteUniteDto {
                        unite: k.into(),
                        lits_actifs: a,
                        lits_occupes: o,
                        lits_libres: (a - o).max(0),
                    }
                })
                .collect(),
        })
    }

    pub async fn capacite_internat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        date: NaiveDate,
    ) -> Result<CapaciteDto, EntDbError> {
        self.exiger_lire_ou_gerer(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = Self::capacite_internat_tx(&mut tx, etab, date).await?;
        tx.commit().await.map_err(db)?;
        Ok(c)
    }

    // ───────────────────────── INT-265 : tableau de rentrée ─────────────────────────

    pub async fn tableau_rentree_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<TableauRentreeDto, EntDbError> {
        self.exiger_gerer(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (rentree, _) = annee_tx(&mut tx, etab, annee).await?;
        let internes = internes_a_tx(&mut tx, etab, rentree).await?;
        let loges = loges_a_tx(&mut tx, etab, rentree).await?;
        let resa: HashMap<Uuid, (NaiveDate, NaiveTime)> = sqlx::query_as::<_, (Uuid, NaiveDate, NaiveTime)>(
            "SELECT r.eleve_id, r.jour, r.debut FROM ent_internat_installation_reservation r \
               JOIN ent_internat_installation_campagne c ON c.etablissement_id = r.etablissement_id AND c.id = r.campagne_id \
              WHERE r.etablissement_id = $1 AND c.annee_id = $2 AND r.statut = 'confirmee'",
        )
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .map(|(e, j, d)| (e, (j, d)))
        .collect();
        let voeux: HashMap<Uuid, i64> = sqlx::query_as::<_, (Uuid, i64)>(
            "SELECT eleve_id, count(*)::bigint FROM ent_internat_voeu_cohabitation \
              WHERE etablissement_id = $1 AND annee_id = $2 AND retire_le IS NULL GROUP BY eleve_id",
        )
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let anciens: HashSet<Uuid> = sqlx::query_scalar::<_, Uuid>(
            "SELECT DISTINCT eleve_id FROM ent_internat_affectation \
              WHERE etablissement_id = $1 AND eleve_id = ANY($2) AND debut < $3 AND (fin IS NULL OR fin >= $3 - 365)",
        )
        .bind(etab)
        .bind(&internes)
        .bind(rentree)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        // Contre-revue M5 : logé par la seule affectation de l'an dernier, jamais close (ni clôture d'année ni
        // reconduction) : « à reconduire », pas « logé ».
        let a_reconduire: HashSet<Uuid> = sqlx::query_scalar::<_, Uuid>(
            "SELECT DISTINCT a.eleve_id FROM ent_internat_affectation a \
              WHERE a.etablissement_id = $1 AND a.eleve_id = ANY($2) AND a.debut < $3 AND a.fin IS NULL \
                AND NOT EXISTS (SELECT 1 FROM ent_internat_affectation b \
                                 WHERE b.etablissement_id = a.etablissement_id AND b.eleve_id = a.eleve_id \
                                   AND b.debut >= $3)",
        )
        .bind(etab)
        .bind(&internes)
        .bind(rentree)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let noms = self
            .noms_rentree(etab, actor, role, &mut tx, &internes)
            .await?;
        tx.commit().await.map_err(db)?;
        let mut lignes: Vec<TableauRentreeLigneDto> = internes
            .iter()
            .map(|e| {
                let (nom, prenom) = noms.get(e).cloned().unwrap_or((None, None));
                let l = loges.get(e);
                TableauRentreeLigneDto {
                    eleve_id: *e,
                    nom,
                    prenom,
                    chambre_code: l.map(|x| x.3.clone()),
                    lit_numero: l.and_then(|x| x.2),
                    installation: resa.get(e).map(|(jour, debut)| CreneauRefDto {
                        jour: *jour,
                        debut: *debut,
                    }),
                    voeux: voeux.get(e).copied().unwrap_or(0),
                    reinscrit: anciens.contains(e),
                    a_reconduire: a_reconduire.contains(e),
                }
            })
            .collect();
        lignes.sort_by(|a, b| {
            (a.nom.is_none(), &a.nom, &a.prenom, a.eleve_id).cmp(&(
                b.nom.is_none(),
                &b.nom,
                &b.prenom,
                b.eleve_id,
            ))
        });
        Ok(TableauRentreeDto {
            annee_id: annee,
            rentree,
            internes: lignes.len() as i64,
            loges: lignes
                .iter()
                .filter(|l| l.chambre_code.is_some() && !l.a_reconduire)
                .count() as i64,
            a_reconduire: lignes.iter().filter(|l| l.a_reconduire).count() as i64,
            installations_reservees: lignes.iter().filter(|l| l.installation.is_some()).count()
                as i64,
            lignes,
        })
    }

    // ───────────────────────── INT-229 : clôture d'année ─────────────────────────

    /// Clôt l'année de l'internat : chaque affectation encore ouverte qui a commencé au plus tard le dernier jour de
    /// l'année prend fin ce jour-là (elle peut l'être à l'avance, dès juin : l'élève reste logé jusqu'à cette date) ;
    /// les séjours sont resynchronisés depuis le régime daté (R-IT1). Une seule clôture par année : un rejeu rend la
    /// clôture existante sans rien changer.
    pub async fn clore_annee_internat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &ClotureSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<ClotureDto, EntDbError> {
        self.exiger_gerer(etab, actor, role).await?;
        if !s.confirmer {
            return Err(invalide("clôture de l'année à confirmer explicitement"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (debut_annee, fin) = annee_tx(&mut tx, etab, s.annee_id).await?;
        // Verrou consultatif : deux clôtures simultanées de la même année se sérialisent.
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('internat_cloture:' || $1::text, 0))",
        )
        .bind(s.annee_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let existante: Option<(NaiveDate, i32, i32)> = sqlx::query_as(
            "SELECT fin, affectations_closes, sejours_resynchronises FROM ent_internat_cloture_annee \
              WHERE etablissement_id = $1 AND annee_id = $2",
        )
        .bind(etab)
        .bind(s.annee_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some((fin, a, se)) = existante {
            tx.commit().await.map_err(db)?;
            return Ok(ClotureDto {
                annee_id: s.annee_id,
                fin,
                affectations_closes: a,
                sejours_resynchronises: se,
                deja_close: true,
            });
        }
        // Bornes du geste (contre-revue E1) : une année qui n'a pas commencé ne se clôt pas ; après la rentrée suivante,
        // clore terminerait dans le passé les affectations d'internes encore logés (et libérerait des lits occupés).
        let aujourdhui = jour_local_tx(&mut tx, etab, maintenant).await?;
        if aujourdhui < debut_annee {
            return Err(conflit(
                "cette année n'a pas commencé : elle ne se clôt pas",
            ));
        }
        let suivante_commencee: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_annee_scolaire \
              WHERE etablissement_id = $1 AND date_debut > $2 AND date_debut <= $3)",
        )
        .bind(etab)
        .bind(fin)
        .bind(aujourdhui)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if suivante_commencee {
            return Err(conflit(
                "l'année suivante a commencé : terminez les affectations une à une à la date réelle de départ",
            ));
        }
        let closes: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "UPDATE ent_internat_affectation SET fin = $2, modifie_le = now() \
              WHERE etablissement_id = $1 AND fin IS NULL AND debut <= $2 RETURNING id, eleve_id",
        )
        .bind(etab)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut eleves: BTreeSet<Uuid> = BTreeSet::new();
        for (id, eleve) in &closes {
            eleves.insert(*eleve);
            publier(
                &mut tx,
                etab,
                types::INTERNAT_AFFECTATION,
                AggregateKind::Internat,
                *id,
                Some(*eleve),
                json!({ "fin": fin.to_string(), "cloture": true, "motif": "fin_annee" }),
                Some(actor),
                Causalite::default(),
            )
            .await?;
        }
        for e in &eleves {
            synchroniser_sejours_tx(&mut tx, etab, *e, fin, Some(actor)).await?;
        }
        let (nb_aff, nb_sej) = (
            i32::try_from(closes.len()).unwrap_or(i32::MAX),
            i32::try_from(eleves.len()).unwrap_or(i32::MAX),
        );
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_internat_cloture_annee (id, etablissement_id, annee_id, fin, affectations_closes, \
                    sejours_resynchronises, close_par, close_le) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.annee_id)
        .bind(fin)
        .bind(nb_aff)
        .bind(nb_sej)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        publier(
            &mut tx,
            etab,
            types::INTERNAT_ANNEE_CLOSE,
            AggregateKind::Internat,
            id,
            None,
            json!({
                "annee_id": s.annee_id,
                "fin": fin.to_string(),
                "affectations_closes": nb_aff,
                "sejours_resynchronises": nb_sej,
            }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ClotureDto {
            annee_id: s.annee_id,
            fin,
            affectations_closes: nb_aff,
            sejours_resynchronises: nb_sej,
            deja_close: false,
        })
    }
}

fn affectation_rentree_dto(a: &AffectationInternat) -> AffectationRentreeDto {
    AffectationRentreeDto {
        affectation_id: a.id,
        eleve_id: a.eleve_id,
        chambre_id: a.chambre_id,
        lit_id: a.lit_id,
        debut: a.debut,
    }
}

#[cfg(test)]
mod tests_purs {
    use super::*;

    fn u(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn cand(n: u128, public: Option<PublicChambre>, niveau: &str) -> ACandidat {
        ACandidat {
            id: u(n),
            public,
            niveau: Some(niveau.into()),
            pmr: false,
        }
    }

    fn chambre(n: u128, code: &str, public: PublicChambre, lits: i16) -> AChambre {
        AChambre {
            id: u(n),
            code: code.into(),
            public,
            pmr: false,
            ordre: (0, code.into()),
            lits_libres: (1..=lits).map(|i| (u(n * 100 + i as u128), i)).collect(),
            occupants: vec![],
        }
    }

    #[test]
    fn creneaux_par_pas_sans_deborder_ni_les_fermes() {
        let j = NaiveDate::from_ymd_opt(2026, 8, 30).unwrap();
        let h = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        let jours = vec![InstallationJourDto {
            jour: j,
            ouverture: h(14, 0),
            fermeture: h(15, 10),
        }];
        let fermes: HashSet<_> = [(j, h(14, 30))].into_iter().collect();
        let c = creneaux_de(&jours, 30, &fermes);
        assert_eq!(
            c,
            vec![(j, h(14, 0), h(14, 30))],
            "14 h 30 fermé, 15 h déborderait 15 h 10"
        );
        // Près de minuit : pas de débordement sur le jour suivant.
        let tard = vec![InstallationJourDto {
            jour: j,
            ouverture: h(23, 0),
            fermeture: h(23, 59),
        }];
        assert_eq!(creneaux_de(&tard, 30, &HashSet::new()).len(), 1);
    }

    #[test]
    fn repartition_public_voeux_mutuels_et_incompatibles() {
        let f = Some(PublicChambre::Filles);
        let g = Some(PublicChambre::Garcons);
        let mut e = EntreeRepartition {
            candidats: vec![
                cand(1, g, "2nde"),
                cand(2, g, "2nde"),
                cand(3, g, "1re"),
                cand(4, f, "2nde"),
                cand(5, None, "2nde"),
            ],
            chambres: vec![
                chambre(10, "G1", PublicChambre::Garcons, 2),
                chambre(11, "G2", PublicChambre::Garcons, 2),
                chambre(12, "F1", PublicChambre::Filles, 1),
            ],
            ..Default::default()
        };
        // 1 et 3 se demandent mutuellement ; 2 demande 1 sans réciproque.
        e.voeux = vec![(u(1), u(3), 1), (u(3), u(1), 1), (u(2), u(1), 1)];
        let s = repartir(&e);
        let chambre_de = |i: u128| {
            s.placements
                .iter()
                .find(|p| p.eleve == u(i))
                .map(|p| p.chambre)
        };
        assert_eq!(chambre_de(1), chambre_de(3), "vœu mutuel satisfait");
        assert!(s
            .placements
            .iter()
            .find(|p| p.eleve == u(1))
            .unwrap()
            .raisons
            .contains(&"voeu_mutuel"));
        assert_eq!(chambre_de(4), Some(u(12)), "public des filles");
        assert_ne!(chambre_de(2), chambre_de(1));
        assert_eq!(s.non_places, vec![(u(5), "sexe_inconnu")]);
        assert_eq!((s.voeux_mutuels, s.voeux_mutuels_satisfaits), (1, 1));
        // Déterminisme : même entrée, même sortie.
        assert_eq!(repartir(&e), s);

        // Incompatibilité : la paire mutuelle n'est jamais réunie ; chacun est logé seul.
        e.incompatibles.insert(paire(u(1), u(3)));
        let s2 = repartir(&e);
        let c1 = s2
            .placements
            .iter()
            .find(|p| p.eleve == u(1))
            .map(|p| p.chambre);
        let c3 = s2
            .placements
            .iter()
            .find(|p| p.eleve == u(3))
            .map(|p| p.chambre);
        assert!(c1.is_some() && c3.is_some() && c1 != c3);
        assert_eq!(s2.voeux_mutuels_satisfaits, 0);
    }

    #[test]
    fn repartition_accessibilite_capacite_et_derogation() {
        let g = Some(PublicChambre::Garcons);
        let mut pmr = chambre(20, "A1", PublicChambre::Garcons, 1);
        pmr.pmr = true;
        let mut besoin = cand(1, g, "3e");
        besoin.pmr = true;
        let e = EntreeRepartition {
            candidats: vec![
                cand(2, g, "3e"),
                besoin,
                cand(3, Some(PublicChambre::Filles), "3e"),
            ],
            chambres: vec![pmr.clone(), chambre(21, "B1", PublicChambre::Garcons, 1)],
            ..Default::default()
        };
        let s = repartir(&e);
        let p1 = s.placements.iter().find(|p| p.eleve == u(1)).unwrap();
        assert_eq!(p1.chambre, u(20));
        assert!(p1.raisons.contains(&"accessibilite"));
        assert_eq!(
            s.placements
                .iter()
                .find(|p| p.eleve == u(2))
                .unwrap()
                .chambre,
            u(21)
        );
        assert_eq!(s.non_places, vec![(u(3), "aucune_chambre_compatible")]);
        // Avec une dérogation au public, la fille peut occuper B1 si elle est libre ; sinon capacité épuisée.
        let mut e2 = e.clone();
        e2.derogations_public.insert((u(3), u(21)));
        let s2 = repartir(&e2);
        assert!(
            s2.non_places.contains(&(u(3), "capacite_epuisee"))
                || s2.placements.iter().any(|p| p.eleve == u(3))
        );
    }
}
