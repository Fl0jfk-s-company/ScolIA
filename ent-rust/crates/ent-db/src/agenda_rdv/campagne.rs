//! Campagnes de rendez-vous (socle 19, lot AG5, première tranche) : rencontres parents-professeurs et
//! entretiens. L'organisateur monte la campagne (hôtes, créneaux générés, aperçu), l'ouvre, la suspend ou
//! la ferme ; la famille voit, par enfant, les seuls hôtes habilités sur lui et **réserve** un créneau, ce
//! qui crée un rendez-vous confirmé du moteur AG4 (une seule vérité des rendez-vous).
//!
//! * Un créneau est libre tant qu'aucun rendez-vous actif n'y est rattaché ; une annulation le libère.
//! * Verrou par hôte puis par créneau : deux familles ne prennent jamais le même créneau (R-AG4).
//! * Plafonds : un rendez-vous par hôte et par enfant, N par famille (R-AG24).
//! * Parents d'un même foyer / foyers distincts / interdiction : mêmes règles qu'AG4 (R-AG12).
//!
//! Reste (tranches suivantes) : calcul des hôtes depuis les services, EDT et absences dans la génération,
//! attribution automatique des salles, vagues, parcours de fratrie, liste d'attente, tableau du soir.

use chrono::{DateTime, Duration, NaiveTime, Utc};
use ent_auth::{Action, Role};
use ent_events::{AggregateKind, MetierEventDraft};
use ent_types::agenda::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use super::{
    aviser, charger, est_exclusion, fait, inserer_participant, introuvable, invalide, majeur,
    publier_evt, responsables_a_inviter, role_de,
};
use crate::agenda::tz_sql;
use crate::notifications::db;
use crate::outbox::Publier;
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Pause automatique : après cette durée de créneaux consécutifs, un créneau est laissé vide.
const PAUSE_APRES_MIN: i64 = 90;
/// Créneaux générés au plus par hôte et par appel.
const MAX_CRENEAUX_PAR_HOTE: usize = 60;
/// Fraction de l'horizon : on ne génère pas au-delà.
const HORIZON_JOURS: i64 = 400;

/// Rendez-vous « actif » : il occupe le créneau.
const ACTIF: &str = "EXISTS (SELECT 1 FROM ent_agenda_rdv r
                              WHERE r.etablissement_id = c.etablissement_id AND r.id = c.rdv_id
                                AND r.statut IN ('confirme', 'honore', 'non_venu'))";

#[derive(sqlx::FromRow)]
struct LigneCampagne {
    id: Uuid,
    nom: String,
    nature: String,
    statut: String,
    duree_min: i16,
    ouverture_le: Option<DateTime<Utc>>,
    fermeture_le: Option<DateTime<Utc>>,
    plafond_par_famille: i16,
    un_par_hote: bool,
}

async fn charger_campagne(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<LigneCampagne, EntDbError> {
    let sql = format!(
        "SELECT id, nom, nature, statut, duree_min, ouverture_le, fermeture_le, plafond_par_famille, un_par_hote
           FROM ent_agenda_campagne WHERE etablissement_id = $1 AND id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    );
    sqlx::query_as(&sql)
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

/// Heures de début des créneaux d'un hôte, en minutes depuis le début de plage, pauses comprises.
/// Pure : testée sans base.
pub(crate) fn decalages_creneaux(
    debut: NaiveTime,
    fin: NaiveTime,
    duree_min: i64,
) -> Result<Vec<i64>, EntDbError> {
    if duree_min <= 0 {
        return Err(invalide("durée de créneau invalide"));
    }
    if fin <= debut {
        return Err(invalide("la plage doit finir après son début"));
    }
    let total = (fin - debut).num_minutes();
    if total > 12 * 60 {
        return Err(invalide("plage : 12 heures au plus"));
    }
    let mut v = vec![];
    let mut t = 0;
    let mut depuis_pause = 0;
    while t + duree_min <= total {
        if depuis_pause >= PAUSE_APRES_MIN {
            // Une pause de la durée d'un créneau, seulement s'il reste de quoi recevoir ensuite.
            depuis_pause = 0;
            t += duree_min;
            continue;
        }
        v.push(t);
        t += duree_min;
        depuis_pause += duree_min;
    }
    if v.len() > MAX_CRENEAUX_PAR_HOTE {
        return Err(invalide(
            "trop de créneaux pour un hôte : réduisez la plage",
        ));
    }
    Ok(v)
}

fn fenetre_ouverte(c: &LigneCampagne, maintenant: DateTime<Utc>) -> bool {
    c.statut == "ouverte"
        && c.ouverture_le.is_none_or(|o| maintenant >= o)
        && c.fermeture_le.is_none_or(|f| maintenant < f)
}

impl PgEnt {
    pub(super) async fn campagne_droit(&self, a: &Acteur<'_>) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(
                a.etablissement_id,
                a.user_id,
                a.role,
                Action::AgendaCampagnesGerer,
            )
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    // ───── AGD-192 : créer une campagne ──────────────────────────────────────────────────────────

    pub async fn agenda_campagne_creer(
        &self,
        a: &Acteur<'_>,
        n: NouvelleCampagne,
    ) -> Result<CampagneVue, EntDbError> {
        self.campagne_droit(a).await?;
        let e = a.etablissement_id;
        let nom = n.nom.trim();
        if nom.is_empty() || nom.chars().count() > 120 {
            return Err(invalide("nom : 1 à 120 caractères"));
        }
        let nature = n.nature.as_deref().unwrap_or("scolaire");
        if !NATURES_CAMPAGNE.contains(&nature) {
            return Err(invalide("nature de campagne inconnue"));
        }
        let duree = n.duree_min.unwrap_or(10);
        if !(5..=60).contains(&duree) {
            return Err(invalide("durée d'un créneau : 5 à 60 minutes"));
        }
        let plafond = n.plafond_par_famille.unwrap_or(12);
        if !(1..=30).contains(&plafond) {
            return Err(invalide("plafond par famille : 1 à 30"));
        }
        if let (Some(o), Some(f)) = (n.ouverture_le, n.fermeture_le) {
            if f <= o {
                return Err(invalide("la fermeture doit suivre l'ouverture"));
            }
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_agenda_campagne
                (id, etablissement_id, nom, nature, duree_min, ouverture_le, fermeture_le,
                 plafond_par_famille, un_par_hote, cree_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
        )
        .bind(id)
        .bind(e)
        .bind(nom)
        .bind(nature)
        .bind(duree)
        .bind(n.ouverture_le)
        .bind(n.fermeture_le)
        .bind(plafond)
        .bind(n.un_par_hote.unwrap_or(true))
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let v = campagne_vue(&mut tx, e, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Planning des rendez-vous pris. Avec `campagne` : toute la soirée (organisateur). Sans : mes rendez-vous à
    /// venir comme hôte, toutes campagnes.
    pub async fn agenda_campagne_planning(
        &self,
        a: &Acteur<'_>,
        campagne: Option<Uuid>,
    ) -> Result<Vec<LigneSoiree>, EntDbError> {
        if matches!(a.role, "parent" | "eleve") {
            return Err(EntDbError::Forbidden);
        }
        if campagne.is_some() {
            self.campagne_droit(a).await?;
        }
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let lignes: Vec<(String, Option<String>, Option<String>, Option<String>, String, DateTime<Utc>, DateTime<Utc>)> =
            sqlx::query_as(
                "SELECT p.nom, u.display_name, btrim(concat_ws(' ', el.prenom, el.nom)), s.libelle, h.modalite,
                        c.debut, c.fin
                   FROM ent_agenda_campagne_creneau c
                   JOIN ent_agenda_campagne p ON p.etablissement_id = c.etablissement_id AND p.id = c.campagne_id
                   JOIN ent_agenda_campagne_hote h ON h.etablissement_id = c.etablissement_id AND h.id = c.hote_id
                   JOIN ent_agenda_rdv r ON r.etablissement_id = c.etablissement_id AND r.id = c.rdv_id
                        AND r.statut IN ('confirme', 'honore', 'non_venu')
                   JOIN ent_user u ON u.id = h.user_id
                   LEFT JOIN ent_eleve el ON el.etablissement_id = r.etablissement_id AND el.id = r.eleve_id
                   LEFT JOIN ent_salle s ON s.etablissement_id = h.etablissement_id AND s.id = h.salle_id
                  WHERE c.etablissement_id = $1
                    AND CASE WHEN $2::uuid IS NULL THEN h.user_id = $3 AND c.fin > now() ELSE c.campagne_id = $2 END
                  ORDER BY c.debut, u.display_name LIMIT 2000",
            )
            .bind(e)
            .bind(campagne)
            .bind(a.user_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(
                |(campagne, hote_nom, eleve_nom, salle, modalite, debut, fin)| LigneSoiree {
                    campagne,
                    hote_nom,
                    eleve_nom,
                    salle,
                    modalite,
                    debut,
                    fin,
                },
            )
            .collect())
    }

    /// Nouvelle campagne en brouillon reprenant les réglages et les hôtes d'une autre (ni créneaux ni dates).
    pub async fn agenda_campagne_dupliquer(
        &self,
        a: &Acteur<'_>,
        source: Uuid,
        nom: &str,
    ) -> Result<CampagneVue, EntDbError> {
        self.campagne_droit(a).await?;
        let e = a.etablissement_id;
        let nom = nom.trim();
        if nom.is_empty() || nom.chars().count() > 120 {
            return Err(invalide("nom : 1 à 120 caractères"));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let copie = sqlx::query(
            "INSERT INTO ent_agenda_campagne
                (id, etablissement_id, nom, nature, duree_min, plafond_par_famille, un_par_hote, cree_par_user_id)
             SELECT $3, etablissement_id, $4, nature, duree_min, plafond_par_famille, un_par_hote, $5
               FROM ent_agenda_campagne WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(source)
        .bind(id)
        .bind(nom)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if copie.rows_affected() == 0 {
            return Err(introuvable());
        }
        sqlx::query(
            "INSERT INTO ent_agenda_campagne_hote (id, etablissement_id, campagne_id, user_id, salle_id, modalite)
             SELECT gen_random_uuid(), etablissement_id, $3, user_id, salle_id, modalite
               FROM ent_agenda_campagne_hote WHERE etablissement_id = $1 AND campagne_id = $2",
        )
        .bind(e)
        .bind(source)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let v = campagne_vue(&mut tx, e, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ───── AGD-194 : ajouter un hôte ─────────────────────────────────────────────────────────────

    pub async fn agenda_campagne_ajouter_hote(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        h: AjouterHoteCampagne,
    ) -> Result<CampagneVue, EntDbError> {
        self.campagne_droit(a).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let c = charger_campagne(&mut tx, e, id, true).await?;
        if c.statut == "close" {
            return Err(EntDbError::ConflitDossier("cette campagne est close"));
        }
        let Some(role) = role_de(&mut tx, e, h.user_id).await? else {
            return Err(introuvable());
        };
        if matches!(Role::parse(&role), None | Some(Role::Parent | Role::Eleve)) {
            return Err(invalide("un hôte est un membre du personnel"));
        }
        let (modalite, _) = self
            .rdv_valider_lieu(&mut tx, e, &h.modalite, h.salle_id, &None)
            .await?;
        let r = sqlx::query(
            "INSERT INTO ent_agenda_campagne_hote (id, etablissement_id, campagne_id, user_id, salle_id, modalite)
             VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (etablissement_id, campagne_id, user_id) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(e)
        .bind(id)
        .bind(h.user_id)
        .bind(h.salle_id)
        .bind(&modalite)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(EntDbError::ConflitDossier(
                "cet hôte fait déjà partie de la campagne",
            ));
        }
        let v = campagne_vue(&mut tx, e, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ───── AGD-195 : générer les créneaux ────────────────────────────────────────────────────────

    /// Génère les créneaux d'un jour pour un hôte (ou tous) ; ceux qui chevauchent un rendez-vous déjà
    /// confirmé de l'hôte ou un créneau existant sont ignorés. Renvoie le nombre de créneaux créés.
    pub async fn agenda_campagne_generer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        g: GenererCreneaux,
    ) -> Result<i64, EntDbError> {
        self.campagne_droit(a).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let c = charger_campagne(&mut tx, e, id, true).await?;
        if c.statut == "close" {
            return Err(EntDbError::ConflitDossier("cette campagne est close"));
        }
        let aujourdhui = self.aujourdhui_etablissement_conn(&mut tx, e).await?;
        if g.jour < aujourdhui || g.jour > aujourdhui + Duration::days(HORIZON_JOURS) {
            return Err(invalide("jour : entre aujourd'hui et 400 jours"));
        }
        let decalages = decalages_creneaux(g.heure_debut, g.heure_fin, i64::from(c.duree_min))?;
        let hotes: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, user_id FROM ent_agenda_campagne_hote
              WHERE etablissement_id = $1 AND campagne_id = $2 AND ($3::uuid IS NULL OR user_id = $3)
              ORDER BY created_at, id",
        )
        .bind(e)
        .bind(id)
        .bind(g.hote_user_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if hotes.is_empty() {
            return Err(EntDbError::ConflitDossier(
                "aucun hôte dans la campagne pour ce choix",
            ));
        }
        let tz = tz_sql("$1");
        let sql = format!(
            "WITH b AS (SELECT (($4::timestamp) AT TIME ZONE {tz}) AS d,
                               (($4::timestamp + make_interval(mins => $5)) AT TIME ZONE {tz}) AS f)
             INSERT INTO ent_agenda_campagne_creneau (id, etablissement_id, campagne_id, hote_id, debut, fin)
             SELECT $6, $1, $2, $3, b.d, b.f FROM b
              WHERE NOT EXISTS (SELECT 1 FROM ent_agenda_campagne_creneau x
                                 WHERE x.etablissement_id = $1 AND x.hote_id = $3
                                   AND tstzrange(x.debut, x.fin) && tstzrange(b.d, b.f))
                AND NOT EXISTS (SELECT 1 FROM ent_agenda_rdv r
                                 WHERE r.etablissement_id = $1 AND r.hote_user_id = $7
                                   AND r.statut IN ('confirme', 'honore', 'non_venu')
                                   AND tstzrange(r.debut, r.fin) && tstzrange(b.d, b.f))"
        );
        let mut crees = 0i64;
        for (hote_id, user_id) in hotes {
            // Cours, rendez-vous, réunions et plages déclarées de l'hôte ce jour-là : aucun créneau dessus.
            let occupe = if g.eviter_occupations.unwrap_or(true) {
                let mut o = self.occupations_agenda(e, user_id, g.jour, g.jour).await?;
                o.extend(self.occupations_cours(e, user_id, g.jour).await?);
                o
            } else {
                Vec::new()
            };
            sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 19))")
                .bind(user_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            for d in &decalages {
                let local = g.jour.and_time(g.heure_debut) + Duration::minutes(*d);
                let fin_locale = local + Duration::minutes(i64::from(c.duree_min));
                if occupe
                    .iter()
                    .any(|(deb, fin)| *deb < fin_locale && *fin > local)
                {
                    continue;
                }
                let r = sqlx::query(&sql)
                    .bind(e)
                    .bind(id)
                    .bind(hote_id)
                    .bind(local)
                    .bind(i32::from(c.duree_min))
                    .bind(Uuid::new_v4())
                    .bind(user_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                crees += r.rows_affected() as i64;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(crees)
    }

    // ───── AGD-196 : bloquer / débloquer un créneau ──────────────────────────────────────────────

    /// L'organisateur, ou l'hôte pour ses propres créneaux. Un créneau déjà réservé ne se bloque pas.
    pub async fn agenda_campagne_bloquer(
        &self,
        a: &Acteur<'_>,
        creneau_id: Uuid,
        bloque: bool,
    ) -> Result<(), EntDbError> {
        let e = a.etablissement_id;
        let organisateur = self.campagne_droit(a).await.is_ok();
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let row: Option<(Uuid, bool, bool)> = sqlx::query_as(&format!(
            "SELECT h.user_id, c.bloque, {ACTIF}
               FROM ent_agenda_campagne_creneau c
               JOIN ent_agenda_campagne_hote h ON h.etablissement_id = c.etablissement_id AND h.id = c.hote_id
              WHERE c.etablissement_id = $1 AND c.id = $2 FOR UPDATE OF c"
        ))
        .bind(e)
        .bind(creneau_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((hote, _, reserve)) = row else {
            return Err(introuvable());
        };
        if !organisateur && hote != a.user_id {
            return Err(introuvable());
        }
        if bloque && reserve {
            return Err(EntDbError::ConflitDossier(
                "ce créneau est réservé : annulez d'abord le rendez-vous",
            ));
        }
        sqlx::query(
            "UPDATE ent_agenda_campagne_creneau SET bloque = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(creneau_id)
        .bind(bloque)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ───── AGD-201, 202, 203 : aperçu, ouverture, suspension, fermeture ──────────────────────────

    pub async fn agenda_campagne_lire(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<CampagneVue, EntDbError> {
        self.campagne_droit(a).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        campagne_vue(&mut tx, e, id).await
    }

    pub async fn agenda_campagnes(&self, a: &Acteur<'_>) -> Result<Vec<CampagneVue>, EntDbError> {
        self.campagne_droit(a).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_agenda_campagne WHERE etablissement_id = $1
              ORDER BY created_at DESC, id LIMIT 100",
        )
        .bind(e)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut v = vec![];
        for id in ids {
            v.push(campagne_vue(&mut tx, e, id).await?);
        }
        Ok(v)
    }

    /// `action` : `ouvrir`, `suspendre` ou `fermer`.
    pub async fn agenda_campagne_statut(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        action: &str,
    ) -> Result<CampagneVue, EntDbError> {
        self.campagne_droit(a).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let c = charger_campagne(&mut tx, e, id, true).await?;
        let (nouveau, evenement) = match (action, c.statut.as_str()) {
            ("ouvrir", "brouillon" | "suspendue") => ("ouverte", "agenda.campagne_ouverte"),
            ("suspendre", "ouverte") => ("suspendue", "agenda.campagne_modifiee"),
            ("fermer", "ouverte" | "suspendue") => ("close", "agenda.campagne_close"),
            ("ouvrir" | "suspendre" | "fermer", _) => {
                return Err(EntDbError::ConflitDossier(
                    "cette action n'est pas possible dans l'état actuel de la campagne",
                ))
            }
            _ => return Err(invalide("action : ouvrir, suspendre ou fermer")),
        };
        if action == "ouvrir" {
            let (n,): (i64,) = sqlx::query_as(
                "SELECT count(*) FROM ent_agenda_campagne_creneau
                  WHERE etablissement_id = $1 AND campagne_id = $2 AND NOT bloque",
            )
            .bind(e)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if n == 0 {
                return Err(EntDbError::ConflitDossier(
                    "aucun créneau : générez les créneaux des hôtes avant d'ouvrir",
                ));
            }
            if c.fermeture_le.is_some_and(|f| f <= Utc::now()) {
                return Err(EntDbError::ConflitDossier(
                    "la date de fermeture est déjà passée",
                ));
            }
        }
        sqlx::query(
            "UPDATE ent_agenda_campagne SET statut = $3, version = version + 1, updated_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(id)
        .bind(nouveau)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.publier(MetierEventDraft {
            etablissement_id: e,
            type_name: evenement.to_string(),
            aggregate: AggregateKind::AgendaCampagne,
            aggregate_id: id,
            eleve_id: None,
            payload: json!({ "campagne_id": id }),
            actor_user_id: Some(a.user_id.to_string()),
        })
        .await?;
        let v = campagne_vue(&mut tx, e, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ───── AGD-204 : les créneaux, côté famille ──────────────────────────────────────────────────

    /// Qui peut agir pour cet enfant : un responsable avec autorité parentale (`famille`) ou son compte.
    async fn campagne_initiative(
        &self,
        conn: &mut PgConnection,
        a: &Acteur<'_>,
        eleve: Uuid,
    ) -> Result<&'static str, EntDbError> {
        let e = a.etablissement_id;
        let (ok, init): (bool, &'static str) = match Role::parse(a.role) {
            Some(Role::Parent) => (
                sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien_rendez_vous
                      WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3 AND autorite_parentale)",
                )
                .bind(e)
                .bind(a.user_id)
                .bind(eleve)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?,
                "famille",
            ),
            Some(Role::Eleve) => (
                sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM ent_eleve_compte
                      WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3)",
                )
                .bind(e)
                .bind(a.user_id)
                .bind(eleve)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?,
                "eleve",
            ),
            _ => return Err(EntDbError::Forbidden),
        };
        if ok {
            Ok(init)
        } else {
            Err(introuvable())
        }
    }

    /// Campagnes dont la réservation est ouverte aujourd'hui et où au moins un hôte suit cet enfant.
    pub async fn agenda_campagnes_ouvertes(
        &self,
        a: &Acteur<'_>,
        eleve_id: Uuid,
    ) -> Result<Vec<CampagneOuverteVue>, EntDbError> {
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        self.campagne_initiative(&mut tx, a, eleve_id).await?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_agenda_campagne WHERE etablissement_id = $1 AND statut = 'ouverte'
              ORDER BY created_at DESC, id LIMIT 50",
        )
        .bind(e)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut sortie = vec![];
        for id in ids {
            let c = charger_campagne(&mut tx, e, id, false).await?;
            if !fenetre_ouverte(&c, Utc::now()) {
                continue;
            }
            let hotes: Vec<Uuid> = sqlx::query_scalar(
                "SELECT user_id FROM ent_agenda_campagne_hote WHERE etablissement_id = $1 AND campagne_id = $2",
            )
            .bind(e)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for user in hotes {
                let Some(role) = role_de(&mut tx, e, user).await? else {
                    continue;
                };
                if self
                    .autoriser_eleve(e, user, &role, Action::AgendaRdvProposer, eleve_id)
                    .await?
                {
                    let v = campagne_vue(&mut tx, e, id).await?;
                    sortie.push(CampagneOuverteVue {
                        id,
                        nom: v.nom,
                        duree_min: v.duree_min,
                        fermeture_le: v.fermeture_le,
                    });
                    break;
                }
            }
        }
        Ok(sortie)
    }

    /// Créneaux d'une campagne ouverte, pour un enfant : seuls les hôtes habilités sur lui.
    pub async fn agenda_campagne_creneaux(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        eleve_id: Uuid,
    ) -> Result<Vec<CreneauCampagneVue>, EntDbError> {
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        self.campagne_initiative(&mut tx, a, eleve_id).await?;
        let c = charger_campagne(&mut tx, e, id, false).await?;
        if !fenetre_ouverte(&c, Utc::now()) {
            return Err(EntDbError::ConflitDossier(
                "les réservations de cette campagne ne sont pas ouvertes",
            ));
        }
        let hotes: Vec<(Uuid, Uuid, Option<String>, Option<String>, String)> = sqlx::query_as(
            "SELECT h.id, h.user_id, u.display_name, s.libelle, h.modalite
               FROM ent_agenda_campagne_hote h
               JOIN ent_user u ON u.id = h.user_id
               LEFT JOIN ent_salle s ON s.etablissement_id = h.etablissement_id AND s.id = h.salle_id
              WHERE h.etablissement_id = $1 AND h.campagne_id = $2 ORDER BY u.display_name, h.id",
        )
        .bind(e)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut sortie = vec![];
        for (hote_id, user, nom, salle, modalite) in hotes {
            let Some(role) = role_de(&mut tx, e, user).await? else {
                continue;
            };
            if !self
                .autoriser_eleve(e, user, &role, Action::AgendaRdvProposer, eleve_id)
                .await?
            {
                continue;
            }
            let deja: Option<Uuid> = sqlx::query_scalar(&format!(
                "SELECT c.rdv_id FROM ent_agenda_campagne_creneau c
                  JOIN ent_agenda_rdv r ON r.etablissement_id = c.etablissement_id AND r.id = c.rdv_id
                  WHERE c.etablissement_id = $1 AND c.hote_id = $2 AND r.eleve_id = $3
                    AND r.statut IN ('confirme', 'honore', 'non_venu') AND {ACTIF} LIMIT 1"
            ))
            .bind(e)
            .bind(hote_id)
            .bind(eleve_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .flatten();
            let rows: Vec<(Uuid, DateTime<Utc>, DateTime<Utc>, bool)> = sqlx::query_as(&format!(
                "SELECT c.id, c.debut, c.fin, (NOT c.bloque AND NOT {ACTIF}
                        AND NOT EXISTS (SELECT 1 FROM ent_agenda_campagne_attente w
                                         WHERE w.etablissement_id = c.etablissement_id AND w.creneau_id = c.id
                                           AND w.statut = 'propose' AND w.propose_jusqua > now()
                                           AND NOT (w.user_id = $3 AND w.eleve_id = $4)))
                   FROM ent_agenda_campagne_creneau c
                  WHERE c.etablissement_id = $1 AND c.hote_id = $2 AND c.debut > now() AND NOT c.bloque
                  ORDER BY c.debut"
            ))
            .bind(e)
            .bind(hote_id)
            .bind(a.user_id)
            .bind(eleve_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for (cid, debut, fin, libre) in rows {
                sortie.push(CreneauCampagneVue {
                    id: cid,
                    hote_user_id: user,
                    hote_nom: nom.clone(),
                    salle_libelle: salle.clone(),
                    modalite: modalite.clone(),
                    debut,
                    fin,
                    libre,
                    deja_reserve_rdv_id: deja,
                });
            }
        }
        Ok(sortie)
    }

    // ───── AGD-160 : réserver un créneau ─────────────────────────────────────────────────────────

    pub async fn agenda_campagne_reserver(
        &self,
        a: &Acteur<'_>,
        creneau_id: Uuid,
        r: ReserverCreneau,
    ) -> Result<RdvVue, EntDbError> {
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let initiative = self.campagne_initiative(&mut tx, a, r.eleve_id).await?;
        let Some((campagne_id, hote_id, debut, fin, bloque)): Option<(
            Uuid,
            Uuid,
            DateTime<Utc>,
            DateTime<Utc>,
            bool,
        )> = sqlx::query_as(
            "SELECT campagne_id, hote_id, debut, fin, bloque FROM ent_agenda_campagne_creneau
                  WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(creneau_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        else {
            return Err(introuvable());
        };
        let (hote_user, salle, modalite): (Uuid, Option<Uuid>, String) = sqlx::query_as(
            "SELECT user_id, salle_id, modalite FROM ent_agenda_campagne_hote
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(hote_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        // Un hôte à la fois, puis le créneau lui-même : le verrou précède les contrôles (R-AG4).
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 19))")
            .bind(hote_user)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let c = charger_campagne(&mut tx, e, campagne_id, false).await?;
        if !fenetre_ouverte(&c, Utc::now()) {
            return Err(EntDbError::ConflitDossier(
                "les réservations de cette campagne ne sont pas ouvertes",
            ));
        }
        let Some(hote_role) = role_de(&mut tx, e, hote_user).await? else {
            return Err(introuvable());
        };
        if !self
            .autoriser_eleve(
                e,
                hote_user,
                &hote_role,
                Action::AgendaRdvProposer,
                r.eleve_id,
            )
            .await?
        {
            return Err(introuvable());
        }
        let (rdv_courant, bloque_now): (Option<Uuid>, bool) = sqlx::query_as(
            "SELECT rdv_id, bloque FROM ent_agenda_campagne_creneau
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(e)
        .bind(creneau_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if bloque || bloque_now || debut <= Utc::now() {
            return Err(EntDbError::ConflitDossier("ce créneau n'est plus proposé"));
        }
        if let Some(prec) = rdv_courant {
            let actif: bool = sqlx::query_scalar(
                "SELECT statut IN ('confirme', 'honore', 'non_venu') FROM ent_agenda_rdv
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(e)
            .bind(prec)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if actif {
                return Err(EntDbError::ConflitDossier(
                    "ce créneau vient d'être pris : choisissez-en un autre",
                ));
            }
        }
        // Place proposée à quelqu'un de la liste d'attente : réservée à cette personne jusqu'au délai (AGD-208).
        let (retenue,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_agenda_campagne_attente
                             WHERE etablissement_id = $1 AND creneau_id = $2 AND statut = 'propose'
                               AND propose_jusqua > now() AND NOT (user_id = $3 AND eleve_id = $4))",
        )
        .bind(e)
        .bind(creneau_id)
        .bind(a.user_id)
        .bind(r.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if retenue {
            return Err(EntDbError::ConflitDossier(
                "ce créneau est proposé à une autre famille",
            ));
        }
        if c.un_par_hote {
            let (n,): (i64,) = sqlx::query_as(&format!(
                "SELECT count(*) FROM ent_agenda_campagne_creneau c
                   JOIN ent_agenda_rdv r ON r.etablissement_id = c.etablissement_id AND r.id = c.rdv_id
                  WHERE c.etablissement_id = $1 AND c.hote_id = $2 AND r.eleve_id = $3 AND {ACTIF}"
            ))
            .bind(e)
            .bind(hote_id)
            .bind(r.eleve_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if n > 0 {
                return Err(EntDbError::ConflitDossier(
                    "cet enfant a déjà un rendez-vous avec cet enseignant dans cette campagne",
                ));
            }
        }
        let (par_famille,): (i64,) = sqlx::query_as(&format!(
            "SELECT count(*) FROM ent_agenda_campagne_creneau c
               JOIN ent_agenda_rdv r ON r.etablissement_id = c.etablissement_id AND r.id = c.rdv_id
              WHERE c.etablissement_id = $1 AND c.campagne_id = $2 AND r.demande_par_user_id = $3 AND {ACTIF}"
        ))
        .bind(e)
        .bind(campagne_id)
        .bind(a.user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if par_famille >= i64::from(c.plafond_par_famille) {
            return Err(EntDbError::ConflitDossier(
                "plafond de rendez-vous atteint pour cette campagne",
            ));
        }
        // Participants : mêmes règles qu'AG4 (même foyer, foyers distincts, interdiction ; R-AG12).
        let jour = self.aujourdhui_etablissement_conn(&mut tx, e).await?;
        let mut participants: Vec<Uuid> = vec![a.user_id];
        let mut informes: Vec<Uuid> = vec![];
        if initiative == "famille" {
            let inv = responsables_a_inviter(&mut tx, e, r.eleve_id, Some(a.user_id)).await?;
            participants = inv.participants;
            informes = inv.informes;
        } else if !majeur(&mut tx, e, r.eleve_id, jour).await {
            let inv = responsables_a_inviter(&mut tx, e, r.eleve_id, None).await?;
            informes = inv.participants;
        }
        let id = Uuid::new_v4();
        let ins = sqlx::query(
            "INSERT INTO ent_agenda_rdv
                (id, etablissement_id, eleve_id, nature, hote_user_id, initiative, demande_par_user_id,
                 motif_categorie, modalite, salle_id, statut, debut, fin)
             VALUES ($1,$2,$3,$4,$5,$6,$7,'autre',$8,$9,'confirme',$10,$11)",
        )
        .bind(id)
        .bind(e)
        .bind(r.eleve_id)
        .bind(&c.nature)
        .bind(hote_user)
        .bind(initiative)
        .bind(a.user_id)
        .bind(&modalite)
        .bind(salle)
        .bind(debut)
        .bind(fin)
        .execute(&mut *tx)
        .await;
        if let Err(err) = ins {
            return Err(if est_exclusion(&err) {
                EntDbError::ConflitDossier("l'hôte a déjà un rendez-vous sur ce créneau")
            } else {
                db(err)
            });
        }
        for u in &participants {
            let role = if initiative == "eleve" && *u == a.user_id {
                "eleve"
            } else {
                "responsable"
            };
            inserer_participant(&mut tx, e, id, *u, role, false, a.user_id).await?;
        }
        for u in &informes {
            inserer_participant(&mut tx, e, id, *u, "responsable", true, a.user_id).await?;
        }
        sqlx::query(
            "UPDATE ent_agenda_campagne_creneau SET rdv_id = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(creneau_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Cet enfant a sa place : ses inscriptions en attente chez cet hôte sont closes.
        sqlx::query(
            "UPDATE ent_agenda_campagne_attente
                SET statut = CASE WHEN statut = 'propose' AND creneau_id = $3 THEN 'servie' ELSE 'retiree' END,
                    creneau_id = NULL, propose_jusqua = NULL, updated_at = now()
              WHERE etablissement_id = $1 AND hote_id = $2 AND eleve_id = $4 AND statut IN ('attente', 'propose')",
        )
        .bind(e)
        .bind(hote_id)
        .bind(creneau_id)
        .bind(r.eleve_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        fait(&mut tx, e, id, "confirme", Some(a.user_id), None).await?;
        let l = charger(&mut tx, e, id, false).await?;
        let evt = publier_evt(&mut tx, e, &l, "agenda.rdv_confirme", a.user_id).await?;
        aviser(
            &mut tx,
            e,
            &l,
            evt,
            hote_user,
            false,
            "rendezvous_confirme",
            "Rendez-vous confirmé",
            &format!("Un rendez-vous est réservé dans la campagne « {} ».", c.nom),
            &["push"],
        )
        .await?;
        for u in participants.iter().filter(|u| **u != a.user_id) {
            aviser(
                &mut tx,
                e,
                &l,
                evt,
                *u,
                true,
                "rendezvous_confirme",
                "Rendez-vous confirmé",
                "Un rendez-vous concernant votre enfant a été réservé dans votre foyer.",
                &["push"],
            )
            .await?;
        }
        for u in &informes {
            aviser(
                &mut tx,
                e,
                &l,
                evt,
                *u,
                true,
                "rendezvous_autre_parent_informe",
                "Rendez-vous réservé",
                "Un rendez-vous concernant votre enfant a été réservé.",
                &["push"],
            )
            .await?;
        }
        let rel = super::Rel::Participant { informe: false };
        let vue = self.rdv_vue(&mut tx, e, &l, &rel, a.user_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }
}

/// Aperçu complet (organisateur) : hôtes, créneaux, réservés, bloqués ; aucun nom de famille.
async fn campagne_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<CampagneVue, EntDbError> {
    let c = charger_campagne(conn, etab, id, false).await?;
    let hotes: Vec<(Uuid, Option<String>, Option<String>, String, i64, i64)> =
        sqlx::query_as(&format!(
            "SELECT h.user_id, u.display_name, s.libelle, h.modalite,
                count(c.id) FILTER (WHERE NOT c.bloque),
                count(c.id) FILTER (WHERE {ACTIF})
           FROM ent_agenda_campagne_hote h
           JOIN ent_user u ON u.id = h.user_id
           LEFT JOIN ent_salle s ON s.etablissement_id = h.etablissement_id AND s.id = h.salle_id
           LEFT JOIN ent_agenda_campagne_creneau c
                  ON c.etablissement_id = h.etablissement_id AND c.hote_id = h.id
          WHERE h.etablissement_id = $1 AND h.campagne_id = $2
          GROUP BY h.id, u.display_name, s.libelle ORDER BY u.display_name, h.id"
        ))
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    let (total, reserves, bloques): (i64, i64, i64) = sqlx::query_as(&format!(
        "SELECT count(*) FILTER (WHERE NOT c.bloque), count(*) FILTER (WHERE {ACTIF}),
                count(*) FILTER (WHERE c.bloque)
           FROM ent_agenda_campagne_creneau c WHERE c.etablissement_id = $1 AND c.campagne_id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(CampagneVue {
        id: c.id,
        nom: c.nom,
        nature: c.nature,
        statut: c.statut,
        duree_min: c.duree_min,
        ouverture_le: c.ouverture_le,
        fermeture_le: c.fermeture_le,
        plafond_par_famille: c.plafond_par_famille,
        un_par_hote: c.un_par_hote,
        hotes: hotes
            .into_iter()
            .map(
                |(user_id, nom, salle_libelle, modalite, creneaux, reserves)| HoteCampagneVue {
                    user_id,
                    nom,
                    salle_libelle,
                    modalite,
                    creneaux,
                    reserves,
                },
            )
            .collect(),
        creneaux_total: total,
        creneaux_reserves: reserves,
        creneaux_bloques: bloques,
    })
}

impl PgEnt {
    // ───── AGD-151 (aide) : à qui puis-je demander un rendez-vous pour cet enfant ? ──────────────

    /// Membres du personnel habilités sur l'élève (mêmes règles que la demande, R-AG9), 100 au plus.
    /// Nom et fonction seulement : aucune coordonnée (R-AG22). Réservé au responsable ou au compte élève.
    pub async fn agenda_rdv_hotes_possibles(
        &self,
        a: &Acteur<'_>,
        eleve_id: Uuid,
    ) -> Result<Vec<HoteRdvVue>, EntDbError> {
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        self.campagne_initiative(&mut tx, a, eleve_id).await?;
        let membres: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT m.user_id, m.role, u.display_name FROM ent_membership m
               JOIN ent_user u ON u.id = m.user_id
              WHERE m.etablissement_id = $1 AND m.etat = 'ouvert'
                AND m.role NOT IN ('parent', 'eleve', 'psy', 'infirmerie')
              ORDER BY u.display_name, m.user_id",
        )
        .bind(e)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut sortie = vec![];
        for (user, role, nom) in membres {
            if Role::parse(&role).is_none() {
                continue;
            }
            if self
                .autoriser_eleve(e, user, &role, Action::AgendaRdvProposer, eleve_id)
                .await?
            {
                sortie.push(HoteRdvVue {
                    user_id: user,
                    nom,
                    role,
                });
                if sortie.len() >= 100 {
                    break;
                }
            }
        }
        Ok(sortie)
    }
}

/// Délai d'acceptation d'une place proposée depuis la liste d'attente (AGD-208, réglage par défaut).
const DELAI_ATTENTE_HEURES: i64 = 12;

impl PgEnt {
    // ───── AGD-207 : s'inscrire en liste d'attente chez un hôte complet ──────────────────────────

    pub async fn agenda_campagne_attente_inscrire(
        &self,
        a: &Acteur<'_>,
        campagne_id: Uuid,
        i: InscrireAttente,
    ) -> Result<AttenteVue, EntDbError> {
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        self.campagne_initiative(&mut tx, a, i.eleve_id).await?;
        let c = charger_campagne(&mut tx, e, campagne_id, false).await?;
        if !fenetre_ouverte(&c, Utc::now()) {
            return Err(EntDbError::ConflitDossier(
                "les réservations de cette campagne ne sont pas ouvertes",
            ));
        }
        let hote: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_agenda_campagne_hote
              WHERE etablissement_id = $1 AND campagne_id = $2 AND user_id = $3",
        )
        .bind(e)
        .bind(campagne_id)
        .bind(i.hote_user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(hote_id) = hote else {
            return Err(introuvable());
        };
        let Some(role) = role_de(&mut tx, e, i.hote_user_id).await? else {
            return Err(introuvable());
        };
        if !self
            .autoriser_eleve(
                e,
                i.hote_user_id,
                &role,
                Action::AgendaRdvProposer,
                i.eleve_id,
            )
            .await?
        {
            return Err(introuvable());
        }
        // Pas d'attente tant qu'il reste une place libre : on réserve.
        let (libres,): (i64,) = sqlx::query_as(&format!(
            "SELECT count(*) FROM ent_agenda_campagne_creneau c
              WHERE c.etablissement_id = $1 AND c.hote_id = $2 AND NOT c.bloque AND c.debut > now()
                AND NOT {ACTIF}"
        ))
        .bind(e)
        .bind(hote_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if libres > 0 {
            return Err(EntDbError::ConflitDossier(
                "des créneaux sont encore libres chez cet enseignant : réservez-en un",
            ));
        }
        let (deja,): (i64,) = sqlx::query_as(&format!(
            "SELECT count(*) FROM ent_agenda_campagne_creneau c
               JOIN ent_agenda_rdv r ON r.etablissement_id = c.etablissement_id AND r.id = c.rdv_id
              WHERE c.etablissement_id = $1 AND c.hote_id = $2 AND r.eleve_id = $3 AND {ACTIF}"
        ))
        .bind(e)
        .bind(hote_id)
        .bind(i.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja > 0 && c.un_par_hote {
            return Err(EntDbError::ConflitDossier(
                "cet enfant a déjà un rendez-vous avec cet enseignant",
            ));
        }
        let id = Uuid::new_v4();
        let ins = sqlx::query(
            "INSERT INTO ent_agenda_campagne_attente (id, etablissement_id, campagne_id, hote_id, eleve_id, user_id)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(e)
        .bind(campagne_id)
        .bind(hote_id)
        .bind(i.eleve_id)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await;
        if let Err(err) = ins {
            let doublon = err
                .as_database_error()
                .and_then(|d| d.code())
                .is_some_and(|c| c == "23505");
            return Err(if doublon {
                EntDbError::ConflitDossier(
                    "cet enfant est déjà en liste d'attente chez cet enseignant",
                )
            } else {
                db(err)
            });
        }
        let v = attente_vue(&mut tx, e, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Mes inscriptions en attente (celles de la personne connectée seulement).
    pub async fn agenda_campagne_attentes(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<AttenteVue>, EntDbError> {
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_agenda_campagne_attente
              WHERE etablissement_id = $1 AND user_id = $2 AND statut IN ('attente', 'propose')
              ORDER BY created_at LIMIT 100",
        )
        .bind(e)
        .bind(a.user_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut v = vec![];
        for id in ids {
            v.push(attente_vue(&mut tx, e, id).await?);
        }
        Ok(v)
    }

    pub async fn agenda_campagne_attente_retirer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let r = sqlx::query(
            "UPDATE ent_agenda_campagne_attente
                SET statut = 'retiree', creneau_id = NULL, propose_jusqua = NULL, updated_at = now()
              WHERE etablissement_id = $1 AND id = $2 AND user_id = $3 AND statut IN ('attente', 'propose')",
        )
        .bind(e)
        .bind(id)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ───── AGD-208 : proposer la place libérée au premier de la liste (système, avec les rappels) ──

    /// Fait expirer les propositions dépassées puis propose chaque place libre au premier de la file de son
    /// hôte. Idempotent. Renvoie le nombre de propositions faites.
    pub async fn agenda_campagne_attente_servir(
        &self,
        maintenant: DateTime<Utc>,
        etablissement: Option<Uuid>,
    ) -> Result<usize, EntDbError> {
        let etabs = match etablissement {
            Some(e) => vec![e],
            None => crate::tenant_tx::etablissements_systeme(
                self.pool(),
                crate::tenant_tx::ContexteSysteme::JobPlanifie("attente_campagnes"),
            )
            .await
            .map_err(db)?,
        };
        let mut total = 0;
        for e in etabs {
            let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
            sqlx::query(
                "UPDATE ent_agenda_campagne_attente
                    SET statut = 'expiree', creneau_id = NULL, propose_jusqua = NULL, updated_at = now()
                  WHERE etablissement_id = $1 AND statut = 'propose' AND propose_jusqua <= $2",
            )
            .bind(e)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            let file: Vec<(Uuid, Uuid, Uuid, Uuid, Uuid)> = sqlx::query_as(
                "SELECT w.id, w.hote_id, w.user_id, w.eleve_id, w.campagne_id
                   FROM ent_agenda_campagne_attente w
                   JOIN ent_agenda_campagne k ON k.etablissement_id = w.etablissement_id AND k.id = w.campagne_id
                  WHERE w.etablissement_id = $1 AND w.statut = 'attente' AND k.statut = 'ouverte'
                    AND (k.fermeture_le IS NULL OR k.fermeture_le > $2)
                  ORDER BY w.created_at, w.id LIMIT 500
                  FOR UPDATE OF w SKIP LOCKED",
            )
            .bind(e)
            .bind(maintenant)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for (wid, hote_id, user, eleve, campagne) in file {
                let creneau: Option<(Uuid, DateTime<Utc>)> = sqlx::query_as(&format!(
                    "SELECT c.id, c.debut FROM ent_agenda_campagne_creneau c
                      WHERE c.etablissement_id = $1 AND c.hote_id = $2 AND NOT c.bloque AND c.debut > $3
                        AND NOT {ACTIF}
                        AND NOT EXISTS (SELECT 1 FROM ent_agenda_campagne_attente x
                                         WHERE x.etablissement_id = c.etablissement_id AND x.creneau_id = c.id
                                           AND x.statut = 'propose')
                      ORDER BY c.debut LIMIT 1 FOR UPDATE OF c SKIP LOCKED"
                ))
                .bind(e)
                .bind(hote_id)
                .bind(maintenant)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                let Some((cid, debut)) = creneau else {
                    continue;
                };
                let jusqua = (maintenant + Duration::hours(DELAI_ATTENTE_HEURES)).min(debut);
                sqlx::query(
                    "UPDATE ent_agenda_campagne_attente
                        SET statut = 'propose', creneau_id = $3, propose_jusqua = $4, updated_at = now()
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(e)
                .bind(wid)
                .bind(cid)
                .bind(jusqua)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                let evt = tx
                    .publier(MetierEventDraft {
                        etablissement_id: e,
                        type_name: "agenda.attente_servie".to_string(),
                        aggregate: AggregateKind::AgendaCampagne,
                        aggregate_id: campagne,
                        eleve_id: Some(eleve),
                        payload: json!({ "campagne_id": campagne }),
                        actor_user_id: None,
                    })
                    .await?;
                crate::notifications::notifier_personne(
                    &mut tx,
                    crate::notifications::EnvoiAPlanifier {
                        etablissement_id: e,
                        user_id: user,
                        kind: "rendezvous_place_liberee",
                        titre: "Une place s'est libérée",
                        corps: "Une place de rendez-vous s'est libérée : acceptez-la avant la fin du délai.",
                        eleve_id: Some(eleve),
                        notification_id: None,
                        source_type: "evenement",
                        source_id: campagne,
                        cle_dedup: format!("attente:{wid}:{cid}"),
                        droit_requis: Some("lien"),
                        regroupable: false,
                        canaux_voulus: &["push"],
                    },
                    evt.id,
                    maintenant,
                )
                .await?;
                total += 1;
            }
            tx.commit().await.map_err(db)?;
        }
        Ok(total)
    }
}

async fn attente_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<AttenteVue, EntDbError> {
    let (campagne_id, hote_user_id, hote_nom, eleve_id, statut, creneau_id, debut, fin, jusqua): (
        Uuid,
        Uuid,
        Option<String>,
        Uuid,
        String,
        Option<Uuid>,
        Option<DateTime<Utc>>,
        Option<DateTime<Utc>>,
        Option<DateTime<Utc>>,
    ) = sqlx::query_as(
        "SELECT w.campagne_id, h.user_id, u.display_name, w.eleve_id, w.statut, w.creneau_id,
                c.debut, c.fin, w.propose_jusqua
           FROM ent_agenda_campagne_attente w
           JOIN ent_agenda_campagne_hote h ON h.etablissement_id = w.etablissement_id AND h.id = w.hote_id
           JOIN ent_user u ON u.id = h.user_id
           LEFT JOIN ent_agenda_campagne_creneau c ON c.etablissement_id = w.etablissement_id AND c.id = w.creneau_id
          WHERE w.etablissement_id = $1 AND w.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok(AttenteVue {
        id,
        campagne_id,
        hote_user_id,
        hote_nom,
        eleve_id,
        statut,
        creneau_id,
        creneau_debut: debut,
        creneau_fin: fin,
        propose_jusqua: jusqua,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    #[test]
    fn creneaux_sans_pause_courte() {
        let v = decalages_creneaux(h(17, 0), h(18, 0), 10).unwrap();
        assert_eq!(v, vec![0, 10, 20, 30, 40, 50]);
    }

    #[test]
    fn pause_apres_quatre_vingt_dix_minutes() {
        // 17h-20h, 10 min : 9 créneaux (90 min), une pause, puis la suite.
        let v = decalages_creneaux(h(17, 0), h(20, 0), 10).unwrap();
        assert_eq!(&v[..9], &[0, 10, 20, 30, 40, 50, 60, 70, 80]);
        assert_eq!(v[9], 100, "le créneau de 90 min est laissé vide");
        assert_eq!(*v.last().unwrap(), 170);
    }

    #[test]
    fn plages_invalides_refusees() {
        assert!(decalages_creneaux(h(18, 0), h(17, 0), 10).is_err());
        assert!(decalages_creneaux(h(6, 0), h(19, 0), 10).is_err());
        assert!(decalages_creneaux(h(8, 0), h(9, 0), 0).is_err());
        assert!(
            decalages_creneaux(h(8, 0), h(20, 0), 5).is_err(),
            "plus de 60 créneaux"
        );
    }
}
