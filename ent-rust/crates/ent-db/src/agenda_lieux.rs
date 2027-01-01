//! Réservation de lieux (socle 19, lot AG3) et disponibilités (lot AG2, calculées).
//!
//! Toutes les salles du référentiel du socle 5, **salles de classe comprises** (D-058), sont réservables
//! selon un réglage **par salle** (`toujours`, `sur_validation`, `jamais`). La disponibilité vient des ports
//! du socle 10 (`edt_occupation_lieu`, `edt_occupe`, `edt_salles_liberees`), **jamais d'une copie** : un cours
//! supprimé libère la salle ; si un remplaçant est nommé ou le cours rétabli, la réservation **tombe** et le
//! demandeur est prévenu (motif public, salles de rechange). Le motif d'absence n'apparaît jamais.
//!
//! Défauts du Next.js (module réservation de salles) corrigés ici, un test chacun (`tests_agenda_ag3.rs`) :
//! NJ-62 / ND-07 lecture de toutes les réservations sans borne (ici : plage de 42 jours, projection minimale) ;
//! NJ-76 / ND-08 n'importe quel compte annule ou modifie la réservation d'un autre (ici : demandeur,
//! bénéficiaire ou gestionnaire, sinon 404) ; ND-01 double réservation (contrainte d'exclusion en base) ;
//! ND-02 succès partiel silencieux d'une série (rapport par occurrence) ; ND-03 dates passées, heures et
//! horizon non contrôlés ; ND-04 fuseau ; ND-05 HTML dans les e-mails (texte brut) ; ND-06 destinataire fourni
//! par le navigateur (résolu côté serveur) ; ND-09 chemin IA qui ne vérifie ni « réservable » ni l'EDT (une
//! seule commande serveur) ; ND-10 salle supprimée (clé composite) ; ND-11 faux conflits par sous-chaîne
//! (salle par identifiant) ; ND-12 écran plus restrictif que le serveur, auteur d'annulation en texte (fil de
//! faits en ajout seul).

#![allow(clippy::too_many_arguments, clippy::type_complexity)]

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use ent_auth::{Action, Role};
use ent_events::{AggregateKind, MetierEventDraft};
use ent_types::agenda::*;
use serde_json::json;
use uuid::Uuid;

use crate::agenda::{instants, journaliser, nettoyer, tz_sql};
use crate::edt_ports::RessourcePlan;
use crate::notifications::{db, notifier_personne, EnvoiAPlanifier};
use crate::outbox::Publier;
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt};
use crate::structure_etab::structure;
use crate::tenant_tx::TenantTx;

/// Plage maximale d'une lecture de planning (NJ-62 : aucune lecture sans borne).
pub const PLANNING_MAX_JOURS: i64 = 42;
/// Occurrences maximales d'une série de réservations.
pub const SERIE_RESERVATION_MAX: usize = 60;

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

const CATEGORIES: [&str; 4] = ["enseignement", "reunion", "evenement", "autre"];

// ───────────────────────────── Logique pure ─────────────────────────────

/// Intersection de plages libres de plusieurs personnes (AG2, créneau commun) : plages d'au moins `duree`.
pub fn intersection_plages(
    listes: &[Vec<(NaiveTime, NaiveTime)>],
    duree: Duration,
) -> Vec<(NaiveTime, NaiveTime)> {
    let mut it = listes.iter();
    let Some(premiere) = it.next() else {
        return vec![];
    };
    let mut courant: Vec<(NaiveTime, NaiveTime)> = premiere.clone();
    for liste in it {
        let mut suivant = Vec::new();
        for (a, b) in &courant {
            for (c, d) in liste {
                let (debut, fin) = ((*a).max(*c), (*b).min(*d));
                if fin > debut && fin - debut >= duree {
                    suivant.push((debut, fin));
                }
            }
        }
        courant = suivant;
    }
    courant.sort();
    courant
}

/// Ce que l'agenda occupe, à l'heure de l'établissement : (début, fin).
pub type Occupation = (NaiveDateTime, NaiveDateTime);

/// Retire des plages libres ce que l'agenda occupe (rendez-vous, réunions et événements, réservations de salle) :
/// restent les morceaux d'au moins `duree`.
pub fn retirer_occupations(
    libres: Vec<crate::edt_ports::PlageLibre>,
    occupations: &[Occupation],
    duree: Duration,
) -> Vec<crate::edt_ports::PlageLibre> {
    let mut sortie = Vec::new();
    for plage in libres {
        let jour = plage.jour;
        let mut morceaux = vec![(jour.and_time(plage.debut), jour.and_time(plage.fin))];
        for &(od, of) in occupations {
            morceaux = morceaux
                .into_iter()
                .flat_map(|(a, b)| {
                    if of <= a || od >= b {
                        return vec![(a, b)];
                    }
                    let mut reste = Vec::new();
                    if od > a {
                        reste.push((a, od));
                    }
                    if of < b {
                        reste.push((of, b));
                    }
                    reste
                })
                .collect();
        }
        sortie.extend(
            morceaux
                .into_iter()
                .filter(|(a, b)| *b - *a >= duree)
                .map(|(a, b)| crate::edt_ports::PlageLibre {
                    jour,
                    debut: a.time(),
                    fin: b.time(),
                }),
        );
    }
    sortie
}

/// Heures pleines à partir de `debut`, jusqu'à couvrir 18 h : lignes d'un établissement sans grille.
pub fn creneaux_par_defaut(debut: NaiveTime) -> Vec<CreneauGrilleSalle> {
    let limite = NaiveTime::from_hms_opt(18, 0, 0).unwrap_or(NaiveTime::MIN);
    let mut out = Vec::new();
    let mut d = debut;
    while d < limite && out.len() < 24 {
        let (f, debordement) = d.overflowing_add_signed(Duration::hours(1));
        if debordement != 0 {
            break;
        }
        out.push(CreneauGrilleSalle {
            heure_debut: d,
            heure_fin: f,
        });
        d = f;
    }
    out
}

/// Liste lisible des dates d'un e-mail : « le 07/12/2026 à 14:00 » ou « les … à 14:00 : … ».
pub fn liste_dates(dates: &[(NaiveDate, NaiveTime)]) -> String {
    let une = |(j, h): &(NaiveDate, NaiveTime)| {
        format!("{} à {}", j.format("%d/%m/%Y"), h.format("%H:%M"))
    };
    match dates {
        [] => String::new(),
        [d] => format!("le {}", une(d)),
        _ => format!(
            "aux {} dates suivantes : {}",
            dates.len(),
            dates.iter().map(une).collect::<Vec<_>>().join(", ")
        ),
    }
}

/// « (objet ; matière : … ; classe : …) » : ce qui identifie la réservation dans un message.
pub fn precisions(intitule: &str, matiere: Option<&str>, classe: Option<&str>) -> String {
    let mut p = vec![intitule.to_string()];
    p.extend(matiere.map(|m| format!("matière : {m}")));
    p.extend(classe.map(|c| format!("classe : {c}")));
    format!("({})", p.join(" ; "))
}

/// Grille horaire en vigueur pour tout l'établissement (versions, puis ancienne table) ; les
/// récréations ne font pas de ligne. Sans grille : heures pleines depuis le réglage.
async fn creneaux_salles(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<Vec<CreneauGrilleSalle>, EntDbError> {
    let mut lignes: Vec<(NaiveTime, NaiveTime)> = sqlx::query_as(
        "SELECT heure_debut, heure_fin FROM ent_grille_creneau
          WHERE etablissement_id = $1 AND grille_id = ent_grille_pour($1, $2, NULL, NULL)
            AND nature <> 'recreation'
          ORDER BY heure_debut LIMIT 40",
    )
    .bind(etab)
    .bind(jour)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    if lignes.is_empty() {
        lignes = sqlx::query_as(
            "SELECT heure_debut, heure_fin FROM ent_grille_horaire
              WHERE etablissement_id = $1 AND site_id IS NULL ORDER BY heure_debut LIMIT 40",
        )
        .bind(etab)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    }
    if lignes.is_empty() {
        let debut = structure::parametre(conn, etab, "salles.heure_debut_journee")
            .await?
            .as_str()
            .and_then(|s| NaiveTime::parse_from_str(s, "%H:%M").ok())
            .or_else(|| NaiveTime::from_hms_opt(8, 30, 0))
            .unwrap_or(NaiveTime::MIN);
        return Ok(creneaux_par_defaut(debut));
    }
    Ok(lignes
        .into_iter()
        .map(|(heure_debut, heure_fin)| CreneauGrilleSalle {
            heure_debut,
            heure_fin,
        })
        .collect())
}

/// Dates d'une série hebdomadaire (jours 1..7, intervalle en semaines, jusqu'à `au` inclus).
pub fn dates_serie(
    premier: NaiveDate,
    jours: &[i16],
    intervalle: i16,
    au: NaiveDate,
) -> Vec<NaiveDate> {
    let jours: BTreeSet<i16> = jours.iter().copied().collect();
    let lundi0 = premier - Duration::days(i64::from(premier.weekday().num_days_from_monday()));
    let mut out = Vec::new();
    let mut d = premier;
    while d <= au && out.len() <= SERIE_RESERVATION_MAX {
        let lundi = d - Duration::days(i64::from(d.weekday().num_days_from_monday()));
        let semaine = (lundi - lundi0).num_days() / 7;
        if jours.contains(&(d.weekday().number_from_monday() as i16))
            && semaine % i64::from(intervalle.max(1)) == 0
        {
            out.push(d);
        }
        d += Duration::days(1);
    }
    out
}

/// Plages d'indisponibilité (heures murales) découpées jour par jour, bornées à `[du, au]`.
pub fn decouper_par_jour(
    plages: &[(NaiveDateTime, NaiveDateTime)],
    du: NaiveDate,
    au: NaiveDate,
) -> Vec<IndisponibleVue> {
    let minuit = NaiveTime::MIN;
    let fin_jour = NaiveTime::from_hms_opt(23, 59, 0).unwrap_or(NaiveTime::MIN);
    let mut out = Vec::new();
    for (d, f) in plages {
        let mut j = d.date().max(du);
        while j <= f.date().min(au) {
            let hd = if j == d.date() { d.time() } else { minuit };
            let hf = if j == f.date() { f.time() } else { fin_jour };
            if hf > hd {
                out.push(IndisponibleVue {
                    jour: j,
                    heure_debut: hd,
                    heure_fin: hf,
                });
            }
            j += Duration::days(1);
        }
    }
    out
}

async fn reglage(conn: &mut sqlx::PgConnection, etab: Uuid, cle: &str) -> Result<bool, EntDbError> {
    Ok(structure::parametre(conn, etab, cle)
        .await?
        .as_bool()
        .unwrap_or(true))
}

// ───────────────────────────── Accès ─────────────────────────────

struct InfoSalle {
    libelle: String,
    reservable: bool,
}

/// Une plage à contrôler pour une réservation (nouvelle ou déplacée).
struct Creneau {
    salle: Uuid,
    jour: NaiveDate,
    hd: NaiveTime,
    hf: NaiveTime,
    debut: DateTime<Utc>,
    fin: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct LigneReservation {
    id: Uuid,
    salle_id: Uuid,
    salle_libelle: String,
    jour: NaiveDate,
    heure_debut: NaiveTime,
    heure_fin: NaiveTime,
    intitule: String,
    motif_categorie: String,
    demandeur_user_id: Uuid,
    pour_user_id: Option<Uuid>,
    demandeur_nom: Option<String>,
    pour_nom: Option<String>,
    statut: String,
    effectif: Option<i32>,
    mise_en_place: Option<String>,
    commentaire: Option<String>,
    serie_id: Option<Uuid>,
    motif_decision: Option<String>,
    matiere: Option<String>,
    classe: Option<String>,
}

/// Texte facultatif : vide = absent, borné.
fn facultatif(t: Option<&str>, max: usize, m: &'static str) -> Result<Option<String>, EntDbError> {
    let t = t.map(str::trim).filter(|t| !t.is_empty());
    if t.is_some_and(|t| t.chars().count() > max) {
        return Err(invalide(m));
    }
    Ok(t.map(str::to_string))
}

fn select_reservation(tz: &str) -> String {
    format!(
        "SELECT r.id, r.salle_id, s.libelle AS salle_libelle,
                (r.debut AT TIME ZONE {tz})::date AS jour,
                (r.debut AT TIME ZONE {tz})::time AS heure_debut,
                (r.fin AT TIME ZONE {tz})::time AS heure_fin,
                r.intitule, r.motif_categorie, r.demandeur_user_id, r.pour_user_id,
                ud.display_name AS demandeur_nom, up.display_name AS pour_nom,
                r.statut, r.effectif, r.mise_en_place, r.commentaire, r.serie_id, r.motif_decision,
                r.matiere, r.classe
           FROM ent_agenda_reservation r
           JOIN ent_salle s ON s.etablissement_id = r.etablissement_id AND s.id = r.salle_id
           JOIN ent_user ud ON ud.id = r.demandeur_user_id
           LEFT JOIN ent_user up ON up.id = r.pour_user_id"
    )
}

impl LigneReservation {
    /// Projection selon le lecteur (NJ-62) : le commentaire n'est lisible que du demandeur, du
    /// bénéficiaire et du gestionnaire.
    fn vue(self, lecteur: Uuid, gestionnaire: bool) -> ReservationVue {
        let partie = self.demandeur_user_id == lecteur || self.pour_user_id == Some(lecteur);
        let modifiable =
            (partie || gestionnaire) && matches!(self.statut.as_str(), "demandee" | "confirmee");
        ReservationVue {
            id: self.id,
            salle_id: self.salle_id,
            salle_libelle: self.salle_libelle,
            jour: self.jour,
            heure_debut: self.heure_debut,
            heure_fin: self.heure_fin,
            intitule: self.intitule,
            motif_categorie: self.motif_categorie,
            demandeur_nom: self.demandeur_nom,
            pour_nom: self.pour_nom,
            statut: self.statut,
            effectif: self.effectif,
            mise_en_place: self.mise_en_place,
            commentaire: if partie || gestionnaire {
                self.commentaire
            } else {
                None
            },
            je_suis_demandeur: self.demandeur_user_id == lecteur,
            serie_id: self.serie_id,
            motif_decision: self.motif_decision,
            matiere: self.matiere,
            classe: self.classe,
            pour_user_id: self.pour_user_id.filter(|_| partie || gestionnaire),
            modifiable,
            concerne: partie,
        }
    }
}

fn acteur_systeme(etab: Uuid) -> Acteur<'static> {
    // Les ports du socle 10 ne demandent que « personnel » : le job planifié se présente comme tel.
    Acteur {
        etablissement_id: etab,
        user_id: Uuid::nil(),
        role: "admin",
    }
}

impl PgEnt {
    async fn exiger_lieu(&self, a: &Acteur<'_>, action: Action) -> Result<(), EntDbError> {
        self.exiger_action_etab(a.etablissement_id, a.user_id, a.role, action)
            .await
    }

    async fn gestionnaire_lieux(&self, a: &Acteur<'_>) -> Result<bool, EntDbError> {
        self.a_action_etablissement(
            a.etablissement_id,
            a.user_id,
            a.role,
            Action::AgendaLieuxGerer,
        )
        .await
    }

    async fn info_salle(
        &self,
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        salle: Uuid,
        jour: Option<NaiveDate>,
    ) -> Result<InfoSalle, EntDbError> {
        let r: Option<(String, bool)> = sqlx::query_as(
            "SELECT libelle, reservable FROM ent_salle
              WHERE etablissement_id = $1 AND id = $2 AND actif
                AND (ferme_le IS NULL OR $3::date IS NULL OR ferme_le > $3::date)",
        )
        .bind(etab)
        .bind(salle)
        .bind(jour)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let (libelle, reservable) = r.ok_or_else(introuvable)?;
        Ok(InfoSalle {
            libelle,
            reservable,
        })
    }

    async fn regle_de(
        &self,
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        salle: Uuid,
    ) -> Result<RegleLieu, EntDbError> {
        let r: Option<(String, Option<Uuid>, i32, i32, i32)> = sqlx::query_as(
            "SELECT mode, valideur_user_id, delai_min_heures, duree_max_minutes, horizon_jours
               FROM ent_agenda_lieu_regle WHERE etablissement_id = $1 AND salle_id = $2",
        )
        .bind(etab)
        .bind(salle)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        if let Some((mode, valideur_user_id, delai_min_heures, duree_max_minutes, horizon_jours)) = r {
            return Ok(RegleLieu {
                mode,
                valideur_user_id,
                delai_min_heures,
                duree_max_minutes,
                horizon_jours,
            });
        }
        // Salle sans réglage propre : l'horizon est celui de l'établissement.
        Ok(RegleLieu {
            horizon_jours: structure::entier(conn, etab, "salles.horizon_jours").await? as i32,
            ..RegleLieu::default()
        })
    }

    // ───── Règles d'une salle (AGD-242) ───────────────────────────────────────────────────────

    pub async fn agenda_regle_lieu(
        &self,
        a: &Acteur<'_>,
        salle: Uuid,
    ) -> Result<RegleLieu, EntDbError> {
        self.exiger_lieu(a, Action::AgendaLieuxLire).await?;
        let mut c = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let info = self
            .info_salle(&mut c, a.etablissement_id, salle, None)
            .await?;
        let mut regle = self.regle_de(&mut c, a.etablissement_id, salle).await?;
        if !info.reservable {
            regle.mode = "jamais".into();
        }
        Ok(regle)
    }

    pub async fn agenda_parametrer_lieu(
        &self,
        a: &Acteur<'_>,
        salle: Uuid,
        r: RegleLieu,
    ) -> Result<RegleLieu, EntDbError> {
        self.exiger_lieu(a, Action::AgendaLieuxParametrer).await?;
        if !MODES_LIEU.contains(&r.mode.as_str()) {
            return Err(invalide("mode : toujours, sur_validation ou jamais"));
        }
        if !(0..=720).contains(&r.delai_min_heures)
            || !(15..=1440).contains(&r.duree_max_minutes)
            || !(1..=400).contains(&r.horizon_jours)
        {
            return Err(invalide("délai, durée maximale ou horizon hors bornes"));
        }
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        self.info_salle(&mut tx, e, salle, None).await?;
        match (r.mode.as_str(), r.valideur_user_id) {
            ("sur_validation", None) => {
                return Err(invalide("une salle sur validation désigne son valideur"))
            }
            (_, Some(v)) => {
                let (ok,): (bool,) = sqlx::query_as(
                    "SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2
                                     AND etat = 'ouvert' AND role NOT IN ('parent', 'eleve'))",
                )
                .bind(e)
                .bind(v)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if !ok {
                    return Err(invalide(
                        "valideur inconnu : un compte du personnel de l'établissement",
                    ));
                }
            }
            _ => {}
        }
        sqlx::query(
            "INSERT INTO ent_agenda_lieu_regle
                (etablissement_id, salle_id, mode, valideur_user_id, delai_min_heures, duree_max_minutes,
                 horizon_jours, modifie_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)
             ON CONFLICT (etablissement_id, salle_id) DO UPDATE
                SET mode = $3, valideur_user_id = $4, delai_min_heures = $5, duree_max_minutes = $6,
                    horizon_jours = $7, modifie_par_user_id = $8, updated_at = now()",
        )
        .bind(e)
        .bind(salle)
        .bind(&r.mode)
        .bind(r.valideur_user_id)
        .bind(r.delai_min_heures)
        .bind(r.duree_max_minutes)
        .bind(r.horizon_jours)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Un seul réglage : l'écran des salles dit la même chose que l'agenda.
        sqlx::query("UPDATE ent_salle SET reservable = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(e)
            .bind(salle)
            .bind(r.mode != "jamais")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            e,
            "type",
            salle,
            "regle_lieu",
            Some(a.user_id),
            None,
            Some(format!("{} / {}", r.mode, r.horizon_jours)),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    // ───── Recherche d'une salle libre (AGD-231) ───────────────────────────────────────────────

    /// Salles libres sur un créneau : règle de la salle, **emploi du temps réel** (port du socle 10 :
    /// cours, indisponibilités), réservations en cours. Une salle de classe dont le cours est supprimé
    /// est proposée avec sa raison (D-058).
    pub async fn agenda_rechercher_salles(
        &self,
        a: &Acteur<'_>,
        q: RechercheSalle,
    ) -> Result<Vec<SalleDispo>, EntDbError> {
        self.exiger_lieu(a, Action::AgendaLieuxLire).await?;
        if q.heure_fin <= q.heure_debut {
            return Err(invalide("la fin doit suivre le début"));
        }
        let e = a.etablissement_id;
        let mut c = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let (debut, fin, _) = instants(
            &mut c,
            e,
            q.jour,
            Some(q.heure_debut),
            q.jour,
            Some(q.heure_fin),
        )
        .await?;
        let salles: Vec<(Uuid, String, String, Option<i32>, String, Option<String>)> = sqlx::query_as(
            "SELECT s.id, s.code, s.libelle, s.capacite, s.type, s.site FROM ent_salle s
              WHERE s.etablissement_id = $1 AND s.actif AND (s.ferme_le IS NULL OR s.ferme_le > $2)
                AND s.reservable
                AND ($3::int IS NULL OR s.capacite IS NULL OR s.capacite >= $3)
                AND ($4::text IS NULL OR s.type = $4)
                AND NOT EXISTS (SELECT 1 FROM ent_agenda_reservation r
                                 WHERE r.etablissement_id = s.etablissement_id AND r.salle_id = s.id
                                   AND r.statut IN ('demandee', 'confirmee') AND r.debut < $6 AND r.fin > $5)
              ORDER BY s.capacite NULLS LAST, s.code LIMIT 300",
        )
        .bind(e)
        .bind(q.jour)
        .bind(q.capacite_min)
        .bind(q.type_salle.as_deref())
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let liberees = self
            .edt_salles_liberees(a, q.jour, q.jour)
            .await
            .unwrap_or_default();
        let mut out = Vec::new();
        for (id, code, libelle, capacite, type_salle, site) in salles {
            let regle = self.regle_de(&mut c, e, id).await?;
            if regle.mode == "jamais" {
                continue;
            }
            if self
                .edt_occupe(a, id, q.jour, q.heure_debut, q.heure_fin)
                .await?
            {
                continue;
            }
            let raison_libre = liberees
                .iter()
                .find(|l| {
                    l.lieu_id == id && l.heure_debut < q.heure_fin && q.heure_debut < l.heure_fin
                })
                .map(|l| format!("cours de {} supprimé", l.classe));
            out.push(SalleDispo {
                salle_id: id,
                code,
                libelle,
                capacite,
                type_salle,
                site,
                mode: regle.mode,
                raison_libre,
            });
        }
        Ok(out)
    }

    // ───── Planning d'une salle (AGD-232, NJ-62) ───────────────────────────────────────────────

    /// Planning d'une salle sur une plage **bornée** : réservations (qui, intitulé ; commentaire réservé
    /// aux parties et au gestionnaire), cours (classe seule) et créneaux libérés par l'EDT. Aucun élève.
    pub async fn agenda_planning_salle(
        &self,
        a: &Acteur<'_>,
        salle: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<PlanningSalle, EntDbError> {
        self.exiger_lieu(a, Action::AgendaLieuxLire).await?;
        if au < du || (au - du).num_days() >= PLANNING_MAX_JOURS {
            return Err(invalide("plage invalide : 42 jours au plus"));
        }
        let e = a.etablissement_id;
        let gestionnaire = self.gestionnaire_lieux(a).await?;
        let mut c = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let info = self.info_salle(&mut c, e, salle, None).await?;
        let (debut, fin, _) = instants(&mut c, e, du, None, au, None).await?;
        let tz = tz_sql("$1");
        let lignes: Vec<LigneReservation> = sqlx::query_as(&format!(
            "{} WHERE r.etablissement_id = $1 AND r.salle_id = $2 AND r.statut IN ('demandee', 'confirmee')
                AND r.debut < $4 AND r.fin > $3 ORDER BY r.debut LIMIT 500",
            select_reservation(&tz)
        ))
        .bind(e)
        .bind(salle)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let montre_prof = structure::parametre(&mut c, e, "salles.planning_montre_professeur")
            .await?
            .as_bool()
            .unwrap_or(true);
        let creneaux = creneaux_salles(&mut c, e, du).await?;
        drop(c);
        let reservations = lignes
            .into_iter()
            .map(|l| l.vue(a.user_id, gestionnaire))
            .collect();
        let occupation = self.edt_occupation_lieu(a, salle, du, au).await?;
        let seances: Vec<Uuid> = occupation.iter().map(|o| o.seance_id).collect();
        let mut c = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let details: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT s.id, s.matiere_libelle, u.display_name FROM ent_edt_seance s
               LEFT JOIN ent_user u ON u.id = COALESCE(s.remplacant_user_id, s.prof_user_id)
              WHERE s.etablissement_id = $1 AND s.id = ANY($2)",
        )
        .bind(e)
        .bind(&seances)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        // Travaux, examens, fermetures : mêmes plages que celles qui refusent la réservation.
        let indispos: Vec<(NaiveDateTime, NaiveDateTime)> = sqlx::query_as(&format!(
            "SELECT i.du AT TIME ZONE {tz}, i.au AT TIME ZONE {tz} FROM ent_salle_indisponibilite i
              WHERE i.etablissement_id = $1 AND i.salle_id = $2 AND i.annulee_le IS NULL
                AND i.du < $4 AND i.au > $3 ORDER BY i.du"
        ))
        .bind(e)
        .bind(salle)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let reference_ab: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT reference_lundi FROM ent_edt_calendrier_ab WHERE etablissement_id = $1",
        )
        .bind(e)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        drop(c);
        let semaine_ab = reference_ab.map(|r| match domain_eleve::semaine_ab_au_jour(r, du) {
            domain_eleve::EdtSemaineAb::B => "B".to_string(),
            _ => "A".to_string(),
        });
        let cours = occupation
            .into_iter()
            .map(|o| {
                let d = details.iter().find(|d| d.0 == o.seance_id);
                CoursSalleVue {
                    jour: o.jour,
                    heure_debut: o.heure_debut,
                    heure_fin: o.heure_fin,
                    classe: o.classe,
                    matiere: d.map(|d| d.1.clone()),
                    professeur: d.filter(|_| montre_prof).and_then(|d| d.2.clone()),
                }
            })
            .collect();
        let liberees = self
            .edt_salles_liberees(a, du, au)
            .await?
            .into_iter()
            .filter(|l| l.lieu_id == salle)
            .map(|l| LibereeVue {
                jour: l.jour,
                heure_debut: l.heure_debut,
                heure_fin: l.heure_fin,
                raison: format!("cours de {} supprimé", l.classe),
            })
            .collect();
        Ok(PlanningSalle {
            salle_id: salle,
            salle_libelle: info.libelle,
            du,
            au,
            reservations,
            cours,
            liberees,
            indisponibles: decouper_par_jour(&indispos, du, au),
            creneaux,
            semaine_ab,
        })
    }

    /// Salles du référentiel avec leur règle (grille de la semaine, réservation). Aucune donnée d'élève.
    pub async fn agenda_lieux(&self, a: &Acteur<'_>) -> Result<Vec<LieuResume>, EntDbError> {
        self.exiger_lieu(a, Action::AgendaLieuxLire).await?;
        let e = a.etablissement_id;
        let mut c = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let lignes: Vec<(Uuid, String, String, Option<i32>, String, Option<String>, String)> =
            sqlx::query_as(
                "SELECT s.id, s.code, s.libelle, s.capacite, s.type, s.site,
                        CASE WHEN NOT s.reservable THEN 'jamais' ELSE COALESCE(g.mode, 'toujours') END
                   FROM ent_salle s
                   LEFT JOIN ent_agenda_lieu_regle g
                     ON g.etablissement_id = s.etablissement_id AND g.salle_id = s.id
                  WHERE s.etablissement_id = $1 AND s.actif
                    AND (s.ferme_le IS NULL OR s.ferme_le > ent_aujourdhui_etab($1))
                  ORDER BY s.libelle, s.code LIMIT 500",
            )
            .bind(e)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(
                |(salle_id, code, libelle, capacite, type_salle, site, mode)| LieuResume {
                    salle_id,
                    code,
                    libelle,
                    capacite,
                    type_salle,
                    site,
                    mode,
                },
            )
            .collect())
    }

    /// Droits du lecteur, réglages, collègues et demandes qu'il doit valider.
    pub async fn agenda_contexte_lieux(&self, a: &Acteur<'_>) -> Result<ContexteLieux, EntDbError> {
        self.exiger_lieu(a, Action::AgendaLieuxLire).await?;
        let e = a.etablissement_id;
        let gestionnaire = self.gestionnaire_lieux(a).await?;
        let valideur_general = self
            .a_action_etablissement(e, a.user_id, a.role, Action::AgendaLieuxValider)
            .await?;
        let peut_parametrer = self
            .a_action_etablissement(e, a.user_id, a.role, Action::AgendaLieuxParametrer)
            .await?;
        let mut c = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let ouvert = reglage(&mut c, e, "salles.reserver_pour_collegue_ouvert").await?;
        let confirmation = reglage(&mut c, e, "salles.confirmation_demandeur").await?;
        let professeur = reglage(&mut c, e, "salles.planning_montre_professeur").await?;
        let pour_collegue = gestionnaire || ouvert;
        let collegues: Vec<(Uuid, String)> = if pour_collegue || peut_parametrer {
            sqlx::query_as(
                "SELECT DISTINCT u.id, u.display_name FROM ent_membership m
                   JOIN ent_user u ON u.id = m.user_id
                  WHERE m.etablissement_id = $1 AND m.etat = 'ouvert'
                    AND m.role NOT IN ('parent', 'eleve') AND u.display_name IS NOT NULL
                  ORDER BY u.display_name LIMIT 1000",
            )
            .bind(e)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?
        } else {
            vec![]
        };
        let tz = tz_sql("$1");
        let lignes: Vec<LigneReservation> = sqlx::query_as(&format!(
            "{} WHERE r.etablissement_id = $1 AND r.statut = 'demandee' AND r.fin > now()
                AND ($3 OR EXISTS (SELECT 1 FROM ent_agenda_lieu_regle g
                                    WHERE g.etablissement_id = $1 AND g.salle_id = r.salle_id
                                      AND g.valideur_user_id = $2))
              ORDER BY r.debut LIMIT 200",
            select_reservation(&tz)
        ))
        .bind(e)
        .bind(a.user_id)
        .bind(valideur_general)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        // Référentiel proposé à la saisie : libellés seulement, aucune donnée d'élève.
        let matieres: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT libelle FROM ent_matiere
              WHERE etablissement_id = $1 AND archivee_le IS NULL ORDER BY libelle LIMIT 500",
        )
        .bind(e)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let classes: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT cl.code FROM ent_classe cl
               JOIN ent_annee_scolaire an ON an.id = cl.annee_id
              WHERE cl.etablissement_id = $1 AND an.courante AND cl.archivee_le IS NULL
              ORDER BY cl.code LIMIT 500",
        )
        .bind(e)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let heure_debut_journee = structure::parametre(&mut c, e, "salles.heure_debut_journee")
            .await?
            .as_str()
            .unwrap_or("08:30")
            .to_string();
        Ok(ContexteLieux {
            matieres,
            classes,
            heure_debut_journee,
            gestionnaire,
            peut_parametrer,
            peut_reserver_pour_collegue: pour_collegue,
            collegues: collegues
                .into_iter()
                .map(|(user_id, nom)| PersonneResume { user_id, nom })
                .collect(),
            a_valider: lignes
                .into_iter()
                .map(|l| l.vue(a.user_id, gestionnaire))
                .collect(),
            reserver_pour_collegue_ouvert: ouvert,
            confirmation_demandeur: confirmation,
            planning_montre_professeur: professeur,
        })
    }

    /// Réserver au nom d'un autre : compte du personnel, et droit selon le réglage.
    async fn exiger_beneficiaire(
        &self,
        conn: &mut sqlx::PgConnection,
        a: &Acteur<'_>,
        pour: Uuid,
        gestionnaire: bool,
    ) -> Result<(), EntDbError> {
        let e = a.etablissement_id;
        if !gestionnaire && !reglage(conn, e, "salles.reserver_pour_collegue_ouvert").await? {
            return Err(EntDbError::Forbidden);
        }
        let (ok,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2
                             AND etat = 'ouvert' AND role NOT IN ('parent', 'eleve'))",
        )
        .bind(e)
        .bind(pour)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if !ok {
            return Err(invalide(
                "bénéficiaire inconnu : un compte du personnel de l'établissement",
            ));
        }
        Ok(())
    }

    /// Mes réservations à venir (demandeur ou bénéficiaire), plage bornée.
    pub async fn agenda_mes_reservations(
        &self,
        a: &Acteur<'_>,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<ReservationVue>, EntDbError> {
        self.exiger_lieu(a, Action::AgendaLieuxLire).await?;
        if au < du || (au - du).num_days() > 120 {
            return Err(invalide("plage invalide : 120 jours au plus"));
        }
        let e = a.etablissement_id;
        let mut c = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let (debut, fin, _) = instants(&mut c, e, du, None, au, None).await?;
        let tz = tz_sql("$1");
        let lignes: Vec<LigneReservation> = sqlx::query_as(&format!(
            "{} WHERE r.etablissement_id = $1 AND (r.demandeur_user_id = $2 OR r.pour_user_id = $2)
                AND r.debut < $4 AND r.fin > $3 AND r.statut <> 'annulee' ORDER BY r.debut LIMIT 300",
            select_reservation(&tz)
        ))
        .bind(e)
        .bind(a.user_id)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|l| l.vue(a.user_id, false))
            .collect())
    }

    // ───── Réserver (AGD-233, AGD-234, AGD-235) ────────────────────────────────────────────────

    /// Contrôles d'une occurrence, à la date : renvoie la raison du conflit, ou `None` si possible.
    /// `exclues` : les réservations qu'on est en train de déplacer (elles ne se gênent pas elles-mêmes).
    async fn conflit_occurrence(
        &self,
        a: &Acteur<'_>,
        conn: &mut sqlx::PgConnection,
        regle: &RegleLieu,
        c: &Creneau,
        gestionnaire: bool,
        exclues: &[Uuid],
    ) -> Result<Option<String>, EntDbError> {
        let Creneau {
            salle,
            jour,
            hd,
            hf,
            debut,
            fin,
        } = *c;
        let e = a.etablissement_id;
        let maintenant = Utc::now();
        if debut <= maintenant {
            return Ok(Some("ce créneau est passé".into()));
        }
        if !gestionnaire && debut < maintenant + Duration::hours(i64::from(regle.delai_min_heures))
        {
            return Ok(Some(format!(
                "délai minimal de {} h non respecté",
                regle.delai_min_heures
            )));
        }
        let aujourdhui = self.aujourdhui_etablissement(e).await?;
        if !gestionnaire && (jour - aujourdhui).num_days() > i64::from(regle.horizon_jours) {
            return Ok(Some(format!(
                "au-delà de l'horizon de {} jours",
                regle.horizon_jours
            )));
        }
        if (fin - debut).num_minutes() > i64::from(regle.duree_max_minutes) {
            return Ok(Some(format!(
                "durée maximale de {} minutes dépassée",
                regle.duree_max_minutes
            )));
        }
        // Emploi du temps réel (port du socle 10) : qui occupe, par la classe, jamais l'intervenant.
        let occ = self.edt_occupation_lieu(a, salle, jour, jour).await?;
        if let Some(o) = occ.iter().find(|o| o.heure_debut < hf && hd < o.heure_fin) {
            return Ok(Some(format!(
                "occupée par un cours de {} ({}–{})",
                o.classe,
                o.heure_debut.format("%H:%M"),
                o.heure_fin.format("%H:%M")
            )));
        }
        if self.edt_occupe(a, salle, jour, hd, hf).await? {
            return Ok(Some(
                "salle indisponible (travaux, examen ou fermeture)".into(),
            ));
        }
        // Autre réservation : on dit qui (nom et intitulé, comme dans le module d'origine).
        let autre: Option<(Option<String>, String)> = sqlx::query_as(
            "SELECT u.display_name, r.intitule FROM ent_agenda_reservation r
               JOIN ent_user u ON u.id = r.demandeur_user_id
              WHERE r.etablissement_id = $1 AND r.salle_id = $2 AND r.statut IN ('demandee', 'confirmee')
                AND r.debut < $4 AND r.fin > $3 AND r.id <> ALL($5) LIMIT 1",
        )
        .bind(e)
        .bind(salle)
        .bind(debut)
        .bind(fin)
        .bind(exclues)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        if let Some((nom, intitule)) = autre {
            return Ok(Some(format!(
                "déjà réservée par {} : {}",
                nom.unwrap_or_else(|| "un collègue".into()),
                intitule
            )));
        }
        Ok(None)
    }

    /// AGD-241 : la salle est prise par un cours et quelqu'un la souhaite. Les personnes qui traitent les demandes
    /// d'emploi du temps sont prévenues ; l'emploi du temps ne change pas. Une demande par personne, salle et heure.
    pub async fn agenda_demander_echange_salle(
        &self,
        a: &Acteur<'_>,
        n: ent_types::agenda::DemandeEchangeSalle,
    ) -> Result<(), EntDbError> {
        self.exiger_lieu(a, Action::AgendaLieuxReserver).await?;
        let e = a.etablissement_id;
        let motif = n.motif.as_deref().map(str::trim).filter(|m| !m.is_empty());
        if motif.is_some_and(|m| m.chars().count() > 300) {
            return Err(EntDbError::SaisieInvalide("motif : 300 caractères au plus"));
        }
        if n.heure_fin <= n.heure_debut || n.jour < self.aujourdhui_etablissement(e).await? {
            return Err(EntDbError::SaisieInvalide("créneau passé ou vide"));
        }
                let occupation = self.edt_occupation_lieu(a, n.salle_id, n.jour, n.jour).await?;
        let cours = occupation
            .iter()
            .find(|o| o.heure_debut < n.heure_fin && n.heure_debut < o.heure_fin);
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let Some(cours) = cours else {
            // Pas de cours : la salle est peut-être réservée par quelqu'un, on le dit.
            let tz = tz_sql("$1");
            let (reservee,): (bool,) = sqlx::query_as(&format!(
                "SELECT EXISTS (SELECT 1 FROM ent_agenda_reservation r
                  WHERE r.etablissement_id = $1 AND r.salle_id = $2 AND r.statut IN ('demandee', 'confirmee')
                    AND r.debut < (($3::date + $5::time) AT TIME ZONE {tz})
                    AND r.fin > (($3::date + $4::time) AT TIME ZONE {tz}))"
            ))
            .bind(e)
            .bind(n.salle_id)
            .bind(n.jour)
            .bind(n.heure_debut)
            .bind(n.heure_fin)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            return Err(EntDbError::ConflitDossier(if reservee {
                "cette salle est réservée à cette heure : voyez avec la personne qui l'a réservée ou choisissez une autre salle"
            } else {
                "aucun cours n'occupe cette salle à cette heure : réservez-la"
            }));
        };
        let info = self.info_salle(&mut tx, e, n.salle_id, Some(n.jour)).await?;
        let (nom,): (String,) = sqlx::query_as("SELECT display_name FROM ent_user WHERE id = $1")
            .bind(a.user_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let quand = format!(
            "le {} de {} à {}",
            n.jour.format("%d/%m/%Y"),
            n.heure_debut.format("%H:%M"),
            n.heure_fin.format("%H:%M")
        );
        let corps = format!(
            "{nom} souhaite {} {quand}, occupée par le cours de {}.{}",
            info.libelle,
            cours.classe,
            motif.map(|m| format!(" Motif : {m}")).unwrap_or_default()
        );
        let destinataires = self.porteurs_du_droit_conn(&mut tx, e, Action::EdtDemandeTraiter).await?;
        if destinataires.is_empty() {
            return Err(EntDbError::ConflitDossier("personne ne traite les demandes d'emploi du temps"));
        }
        let evt = tx
            .publier(MetierEventDraft {
                etablissement_id: e,
                type_name: "agenda.lieu_demande".to_string(),
                aggregate: AggregateKind::AgendaReservation,
                aggregate_id: n.salle_id,
                eleve_id: None,
                payload: json!({ "salle_id": n.salle_id, "jour": n.jour.to_string() }),
                actor_user_id: Some(a.user_id.to_string()),
            })
            .await?;
        let maintenant = Utc::now();
        for user_id in destinataires {
            // Un second envoi de la même demande ne prévient pas deux fois.
            let (deja,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_notification
                  WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'agenda_lieu_demande' AND corps = $3)",
            )
            .bind(e)
            .bind(user_id)
            .bind(&corps)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if deja {
                continue;
            }
            notifier_personne(
                &mut tx,
                EnvoiAPlanifier {
                    etablissement_id: e,
                    user_id,
                    kind: "agenda_lieu_demande",
                    titre: "Échange de salle demandé",
                    corps: &corps,
                    eleve_id: None,
                    notification_id: None,
                    source_type: "evenement",
                    source_id: n.salle_id,
                    cle_dedup: format!("lieu-echange:{}:{}:{}:{}", n.salle_id, n.jour, n.heure_debut, a.user_id),
                    droit_requis: None,
                    regroupable: false,
                    canaux_voulus: &["email", "push"],
                },
                evt.id,
                maintenant,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Réserve une salle (unitaire ou en série). Les conflits sont **dits par occurrence** ; une série en
    /// conflit n'écrit rien tant que l'auteur ne confirme pas (`confirmer_partiel`). Les mêmes contrôles
    /// valent pour l'écran, l'assistant IA et tout appel : il n'y a qu'une seule commande.
    pub async fn agenda_reserver_lieu(
        &self,
        a: &Acteur<'_>,
        n: NouvelleReservation,
    ) -> Result<RapportReservation, EntDbError> {
        self.exiger_lieu(a, Action::AgendaLieuxReserver).await?;
        let intitule = nettoyer(&n.intitule, 200, "intitulé : 1 à 200 caractères")?;
        let matiere = facultatif(n.matiere.as_deref(), 80, "matière : 80 caractères au plus")?;
        let classe = facultatif(n.classe.as_deref(), 80, "classe : 80 caractères au plus")?;
        if n.heure_fin <= n.heure_debut {
            return Err(invalide("l'heure de fin doit suivre l'heure de début"));
        }
        let categorie = n.motif_categorie.clone().unwrap_or_else(|| "autre".into());
        if !CATEGORIES.contains(&categorie.as_str()) {
            return Err(invalide("catégorie inconnue"));
        }
        if n.effectif.is_some_and(|x| !(1..=2000).contains(&x))
            || n.mise_en_place
                .as_deref()
                .is_some_and(|t| t.chars().count() > 500)
            || n.commentaire
                .as_deref()
                .is_some_and(|t| t.chars().count() > 1000)
        {
            return Err(invalide(
                "effectif, mise en place ou commentaire hors bornes",
            ));
        }
        let dates: Vec<NaiveDate> = match &n.serie {
            None => vec![n.jour],
            Some(s) => {
                let jours: BTreeSet<i16> = s.jours_semaine.iter().copied().collect();
                let inter = s.intervalle_semaines.unwrap_or(1);
                if jours.is_empty()
                    || jours.iter().any(|j| !(1..=7).contains(j))
                    || !(1..=8).contains(&inter)
                {
                    return Err(invalide("série : jours 1 à 7, intervalle 1 à 8 semaines"));
                }
                if s.au < n.jour || s.au > n.jour + Duration::days(400) {
                    return Err(invalide(
                        "la série se termine après son début, dans l'année",
                    ));
                }
                let d = dates_serie(n.jour, &s.jours_semaine, inter, s.au);
                if d.is_empty() || d.len() > SERIE_RESERVATION_MAX {
                    return Err(invalide("série : de 1 à 60 occurrences"));
                }
                d
            }
        };
        let e = a.etablissement_id;
        let gestionnaire = self.gestionnaire_lieux(a).await?;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let info = self
            .info_salle(&mut tx, e, n.salle_id, Some(n.jour))
            .await?;
        let regle = self.regle_de(&mut tx, e, n.salle_id).await?;
        if regle.mode == "jamais" || !info.reservable {
            return Err(EntDbError::ConflitDossier(
                "cette salle n'est pas réservable",
            ));
        }
        if let Some(pour) = n.pour_user_id.filter(|p| *p != a.user_id) {
            self.exiger_beneficiaire(&mut tx, a, pour, gestionnaire)
                .await?;
        }
        // Une réservation à la fois par salle : le verrou précède les contrôles et l'écriture.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 12))")
            .bind(n.salle_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let mut occurrences: Vec<(NaiveDate, DateTime<Utc>, DateTime<Utc>, Option<String>)> =
            Vec::new();
        for jour in &dates {
            let (debut, fin, _) = instants(
                &mut tx,
                e,
                *jour,
                Some(n.heure_debut),
                *jour,
                Some(n.heure_fin),
            )
            .await?;
            let conflit = self
                .conflit_occurrence(
                    a,
                    &mut tx,
                    &regle,
                    &Creneau {
                        salle: n.salle_id,
                        jour: *jour,
                        hd: n.heure_debut,
                        hf: n.heure_fin,
                        debut,
                        fin,
                    },
                    gestionnaire,
                    &[],
                )
                .await?;
            occurrences.push((*jour, debut, fin, conflit));
        }
        let nb_conflits = occurrences.iter().filter(|o| o.3.is_some()).count();
        if n.serie.is_none() && nb_conflits > 0 {
            let msg = occurrences[0].3.clone().unwrap_or_default();
            return Err(EntDbError::ConflitDossierDetail(format!(
                "{} : {msg}",
                info.libelle
            )));
        }
        let mut rapport: Vec<OccurrenceReservation> = occurrences
            .iter()
            .map(|(j, _, _, c)| OccurrenceReservation {
                jour: *j,
                reservation_id: None,
                statut: None,
                conflit: c.clone(),
            })
            .collect();
        if nb_conflits > 0 && !n.confirmer_partiel {
            return Ok(RapportReservation {
                ecrit: false,
                occurrences: rapport,
            });
        }
        let direct = regle.mode != "sur_validation"
            || gestionnaire
            || regle.valideur_user_id == Some(a.user_id);
        let statut = if direct { "confirmee" } else { "demandee" };
        let serie_id = n.serie.as_ref().map(|_| Uuid::new_v4());
        if let (Some(sid), Some(s)) = (serie_id, &n.serie) {
            sqlx::query(
                "INSERT INTO ent_agenda_serie (id, etablissement_id, frequence, intervalle, du, au, cree_par_user_id)
                 VALUES ($1,$2,'hebdomadaire',$3,$4,$5,$6)",
            )
            .bind(sid)
            .bind(e)
            .bind(s.intervalle_semaines.unwrap_or(1))
            .bind(n.jour)
            .bind(s.au)
            .bind(a.user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            for j in s.jours_semaine.iter().copied().collect::<BTreeSet<i16>>() {
                sqlx::query("INSERT INTO ent_agenda_serie_jour (etablissement_id, serie_id, jour_semaine) VALUES ($1,$2,$3)")
                    .bind(e)
                    .bind(sid)
                    .bind(j)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
        }
        let mut premier: Option<(Uuid, DateTime<Utc>)> = None;
        for (i, (jour, debut, fin, conflit)) in occurrences.iter().enumerate() {
            if conflit.is_some() {
                continue;
            }
            let id = Uuid::new_v4();
            let r = sqlx::query(
                "INSERT INTO ent_agenda_reservation
                    (id, etablissement_id, salle_id, debut, fin, demandeur_user_id, pour_user_id, intitule,
                     motif_categorie, effectif, mise_en_place, commentaire, serie_id, statut, matiere, classe)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16)",
            )
            .bind(id)
            .bind(e)
            .bind(n.salle_id)
            .bind(debut)
            .bind(fin)
            .bind(a.user_id)
            .bind(n.pour_user_id.filter(|p| *p != a.user_id))
            .bind(&intitule)
            .bind(&categorie)
            .bind(n.effectif)
            .bind(n.mise_en_place.as_deref().map(str::trim).filter(|t| !t.is_empty()))
            .bind(n.commentaire.as_deref().map(str::trim).filter(|t| !t.is_empty()))
            .bind(serie_id)
            .bind(statut)
            .bind(&matiere)
            .bind(&classe)
            .execute(&mut *tx)
            .await;
            if let Err(err) = r {
                // Filet de sécurité : la contrainte d'exclusion (ND-01) tranche une course que les contrôles
                // n'auraient pas vue.
                if let sqlx::Error::Database(d) = &err {
                    if d.code().as_deref() == Some("23P01") {
                        return Err(EntDbError::ConflitDossier(
                            "cette salle vient d'être réservée",
                        ));
                    }
                }
                return Err(db(err));
            }
            sqlx::query(
                "INSERT INTO ent_agenda_reservation_fait (id, etablissement_id, reservation_id, fait, par_user_id)
                 VALUES ($1,$2,$3,$4,$5)",
            )
            .bind(Uuid::new_v4())
            .bind(e)
            .bind(id)
            .bind(if direct { "confirmee" } else { "demande" })
            .bind(a.user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            rapport[i].reservation_id = Some(id);
            rapport[i].statut = Some(statut.to_string());
            premier.get_or_insert((id, *debut));
            let _ = jour;
        }
        if let Some((id, _)) = premier {
            let evt = tx
                .publier(MetierEventDraft {
                    etablissement_id: e,
                    type_name: if direct {
                        "agenda.lieu_reserve"
                    } else {
                        "agenda.lieu_demande"
                    }
                    .to_string(),
                    aggregate: AggregateKind::AgendaReservation,
                    aggregate_id: id,
                    eleve_id: None,
                    payload: json!({ "reservation_id": id, "salle_id": n.salle_id }),
                    actor_user_id: Some(a.user_id.to_string()),
                })
                .await?;
            let dates: Vec<(NaiveDate, NaiveTime)> = rapport
                .iter()
                .filter(|o| o.reservation_id.is_some())
                .map(|o| (o.jour, n.heure_debut))
                .collect();
            let quand = liste_dates(&dates);
            let detail = precisions(&intitule, matiere.as_deref(), classe.as_deref());
            let maintenant = Utc::now();
            if direct {
                if let Some(pour) = n.pour_user_id.filter(|p| *p != a.user_id) {
                    let corps =
                        format!("{} est réservée pour vous {quand} {detail}.", info.libelle);
                    notifier_personne(
                        &mut tx,
                        EnvoiAPlanifier {
                            etablissement_id: e,
                            user_id: pour,
                            kind: "agenda_lieu_reserve",
                            titre: "Salle réservée pour vous",
                            corps: &corps,
                            eleve_id: None,
                            notification_id: None,
                            source_type: "evenement",
                            source_id: id,
                            cle_dedup: format!("lieu:{id}:reserve"),
                            droit_requis: None,
                            regroupable: false,
                            canaux_voulus: &["email", "push"],
                        },
                        evt.id,
                        maintenant,
                    )
                    .await?;
                }
            } else if let Some(valideur) = regle.valideur_user_id {
                let corps = format!("Demande pour {} {quand} {detail}.", info.libelle);
                notifier_personne(
                    &mut tx,
                    EnvoiAPlanifier {
                        etablissement_id: e,
                        user_id: valideur,
                        kind: "agenda_lieu_demande",
                        titre: "Demande de salle à valider",
                        corps: &corps,
                        eleve_id: None,
                        notification_id: None,
                        source_type: "evenement",
                        source_id: id,
                        cle_dedup: format!("lieu:{id}:demande"),
                        droit_requis: None,
                        regroupable: false,
                        canaux_voulus: &["push"],
                    },
                    evt.id,
                    maintenant,
                )
                .await?;
            }
            if reglage(&mut tx, e, "salles.confirmation_demandeur").await? {
                let corps = format!(
                    "{} : {} {quand} {detail}.",
                    if direct {
                        "Votre réservation est enregistrée"
                    } else {
                        "Votre demande est envoyée au valideur"
                    },
                    info.libelle
                );
                notifier_personne(
                    &mut tx,
                    EnvoiAPlanifier {
                        etablissement_id: e,
                        user_id: a.user_id,
                        kind: "agenda_lieu_confirmation",
                        titre: "Réservation de salle",
                        corps: &corps,
                        eleve_id: None,
                        notification_id: None,
                        source_type: "evenement",
                        source_id: id,
                        cle_dedup: format!("lieu:{id}:confirmation"),
                        droit_requis: None,
                        regroupable: false,
                        canaux_voulus: &["email", "push"],
                    },
                    evt.id,
                    maintenant,
                )
                .await?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(RapportReservation {
            ecrit: true,
            occurrences: rapport,
        })
    }

    // ───── Annuler (AGD-237, AGD-238, NJ-76) ───────────────────────────────────────────────────

    /// Annule une réservation (ou les occurrences à venir de sa série). **Seuls** le demandeur, le
    /// bénéficiaire et le gestionnaire le peuvent : tout autre compte reçoit 404, comme pour une réservation
    /// inexistante (NJ-76). Le gestionnaire qui annule celle d'un autre doit donner un motif, communiqué.
    pub async fn agenda_annuler_reservation(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        an: AnnulationReservation,
    ) -> Result<usize, EntDbError> {
        self.exiger_lieu(a, Action::AgendaLieuxLire).await?;
        let e = a.etablissement_id;
        let gestionnaire = self.gestionnaire_lieux(a).await?;
        let motif = an
            .motif
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map(str::to_string);
        if motif.as_deref().is_some_and(|m| m.chars().count() > 300) {
            return Err(invalide("motif trop long"));
        }
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let r: Option<(
            Uuid,
            Option<Uuid>,
            String,
            Option<Uuid>,
            Uuid,
            DateTime<Utc>,
            String,
            Option<String>,
            Option<String>,
        )> = sqlx::query_as(
            "SELECT demandeur_user_id, pour_user_id, statut, serie_id, salle_id, debut, intitule,
                    matiere, classe
               FROM ent_agenda_reservation WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(e)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (demandeur, pour, statut, serie, salle, debut, intitule, matiere, classe) =
            r.ok_or_else(introuvable)?;
        let partie = demandeur == a.user_id || pour == Some(a.user_id);
        if !partie && !gestionnaire {
            return Err(introuvable());
        }
        if !matches!(statut.as_str(), "demandee" | "confirmee") {
            return Err(EntDbError::ConflitDossier(
                "cette réservation n'est plus active",
            ));
        }
        if !partie && motif.is_none() {
            return Err(invalide(
                "un motif est obligatoire pour annuler la réservation d'un collègue",
            ));
        }
        if !gestionnaire && debut <= Utc::now() {
            return Err(EntDbError::ConflitDossier("cette réservation est passée"));
        }
        let cibles: Vec<(Uuid, DateTime<Utc>)> = if an.portee.as_deref() == Some("serie") {
            let Some(sid) = serie else {
                return Err(invalide("cette réservation ne fait pas partie d'une série"));
            };
            sqlx::query_as(
                "SELECT id, debut FROM ent_agenda_reservation
                  WHERE etablissement_id = $1 AND serie_id = $2 AND statut IN ('demandee', 'confirmee')
                    AND debut >= $3 AND ($4 OR demandeur_user_id = $5 OR pour_user_id = $5)
                  ORDER BY debut FOR UPDATE",
            )
            .bind(e)
            .bind(sid)
            .bind(debut)
            .bind(gestionnaire)
            .bind(a.user_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
        } else {
            vec![(id, debut)]
        };
        let (info_libelle,): (String,) =
            sqlx::query_as("SELECT libelle FROM ent_salle WHERE etablissement_id = $1 AND id = $2")
                .bind(e)
                .bind(salle)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        for (cid, _) in &cibles {
            sqlx::query(
                "UPDATE ent_agenda_reservation SET statut = 'annulee', motif_decision = $3,
                        version = version + 1, updated_at = now() WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(e)
            .bind(cid)
            .bind(&motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "INSERT INTO ent_agenda_reservation_fait (id, etablissement_id, reservation_id, fait, par_user_id, motif_public)
                 VALUES ($1,$2,$3,$4,$5,$6)",
            )
            .bind(Uuid::new_v4())
            .bind(e)
            .bind(cid)
            .bind(if partie { "annulee_demandeur" } else { "annulee_gestionnaire" })
            .bind(a.user_id)
            .bind(&motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let evt = tx
            .publier(MetierEventDraft {
                etablissement_id: e,
                type_name: "agenda.lieu_annule".to_string(),
                aggregate: AggregateKind::AgendaReservation,
                aggregate_id: id,
                eleve_id: None,
                payload: json!({ "reservation_id": id, "nb": cibles.len() }),
                actor_user_id: Some(a.user_id.to_string()),
            })
            .await?;
        // Le destinataire est résolu côté serveur (ND-06) : l'autre partie de la réservation.
        let tz = tz_sql("$1");
        let instants_cibles: Vec<DateTime<Utc>> = cibles.iter().map(|c| c.1).collect();
        let dates: Vec<(NaiveDate, NaiveTime)> = sqlx::query_as(&format!(
            "SELECT (d AT TIME ZONE {tz})::date, (d AT TIME ZONE {tz})::time
               FROM unnest($2::timestamptz[]) AS d ORDER BY d"
        ))
        .bind(e)
        .bind(&instants_cibles)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let quand = liste_dates(&dates);
        let detail = precisions(&intitule, matiere.as_deref(), classe.as_deref());
        let (auteur,): (Option<String>,) =
            sqlx::query_as("SELECT display_name FROM ent_user WHERE id = $1")
                .bind(a.user_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        let mut a_prevenir: BTreeSet<Uuid> = [Some(demandeur), pour]
            .into_iter()
            .flatten()
            .filter(|u| *u != a.user_id)
            .collect();
        if partie && reglage(&mut tx, e, "salles.confirmation_demandeur").await? {
            a_prevenir.insert(a.user_id);
        }
        for u in a_prevenir {
            let corps = format!(
                "La réservation de {info_libelle} {quand} {detail} est annulée par {}.{}",
                auteur.as_deref().unwrap_or("un collègue"),
                motif
                    .as_deref()
                    .map(|m| format!(" Motif : {m}."))
                    .unwrap_or_default()
            );
            notifier_personne(
                &mut tx,
                EnvoiAPlanifier {
                    etablissement_id: e,
                    user_id: u,
                    kind: "agenda_lieu_annule",
                    titre: "Réservation annulée",
                    corps: &corps,
                    eleve_id: None,
                    notification_id: None,
                    source_type: "evenement",
                    source_id: id,
                    cle_dedup: format!("lieu:{id}:annule:{evt_id}", evt_id = evt.id),
                    droit_requis: None,
                    regroupable: false,
                    canaux_voulus: &["email", "push"],
                },
                evt.id,
                Utc::now(),
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(cibles.len())
    }

    // ───── Déplacer ou modifier ──────────────────────────────────────────────────────────────

    /// Déplace (salle, jour, heures) ou corrige une réservation, ou les occurrences à venir de sa série.
    /// Mêmes droits que l'annulation (demandeur, bénéficiaire, gestionnaire ; sinon 404) et mêmes contrôles
    /// qu'à la création pour ce qui bouge. **Tout ou rien** : un conflit est dit par date, rien n'est écrit.
    pub async fn agenda_modifier_reservation(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        m: ModificationReservation,
    ) -> Result<RapportReservation, EntDbError> {
        self.exiger_lieu(a, Action::AgendaLieuxReserver).await?;
        let e = a.etablissement_id;
        let gestionnaire = self.gestionnaire_lieux(a).await?;
        let serie_entiere = m.portee.as_deref() == Some("serie");
        if serie_entiere && m.jour.is_some() {
            return Err(invalide(
                "une série se déplace d'horaire ou de salle, pas de date",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let tz = tz_sql("$1");
        let r: Option<LigneReservation> = sqlx::query_as(&format!(
            "{} WHERE r.etablissement_id = $1 AND r.id = $2 FOR UPDATE OF r",
            select_reservation(&tz)
        ))
        .bind(e)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let r = r.ok_or_else(introuvable)?;
        let partie = r.demandeur_user_id == a.user_id || r.pour_user_id == Some(a.user_id);
        if !partie && !gestionnaire {
            return Err(introuvable());
        }
        if !matches!(r.statut.as_str(), "demandee" | "confirmee") {
            return Err(EntDbError::ConflitDossier(
                "cette réservation n'est plus active",
            ));
        }
        let (debut_actuel,): (DateTime<Utc>,) = sqlx::query_as(
            "SELECT debut FROM ent_agenda_reservation WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !gestionnaire && debut_actuel <= Utc::now() {
            return Err(EntDbError::ConflitDossier("cette réservation est passée"));
        }
        let cibles: Vec<LigneReservation> = if serie_entiere {
            let Some(sid) = r.serie_id else {
                return Err(invalide("cette réservation ne fait pas partie d'une série"));
            };
            sqlx::query_as(&format!(
                "{} WHERE r.etablissement_id = $1 AND r.serie_id = $2 AND r.statut IN ('demandee', 'confirmee')
                    AND r.debut >= $3 AND ($4 OR r.demandeur_user_id = $5 OR r.pour_user_id = $5)
                  ORDER BY r.debut FOR UPDATE OF r",
                select_reservation(&tz)
            ))
            .bind(e)
            .bind(sid)
            .bind(debut_actuel)
            .bind(gestionnaire)
            .bind(a.user_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
        } else {
            vec![r]
        };
        // Les écrans renvoient tout le formulaire, prérempli avec l'occurrence choisie : seul ce qui en
        // diffère est une demande. Une date de la série déjà déplacée à part garde donc sa salle et ses heures.
        let ref_ = cibles.first().ok_or_else(introuvable)?;
        let salle_voulue = m.salle_id.filter(|s| *s != ref_.salle_id);
        let hd_voulue = m.heure_debut.filter(|h| *h != ref_.heure_debut);
        let hf_voulue = m.heure_fin.filter(|h| *h != ref_.heure_fin);
        // Les deux heures vont ensemble : une plage nouvelle s'applique entière à toutes les dates.
        let heures_voulues = (hd_voulue.is_some() || hf_voulue.is_some()).then(|| {
            (
                hd_voulue.unwrap_or(ref_.heure_debut),
                hf_voulue.unwrap_or(ref_.heure_fin),
            )
        });
        if heures_voulues.is_some_and(|(d, f)| f <= d) {
            return Err(invalide("l'heure de fin doit suivre l'heure de début"));
        }
        let visee = |c: &LigneReservation| {
            let (hd, hf) = heures_voulues.unwrap_or((c.heure_debut, c.heure_fin));
            let v = (
                salle_voulue.unwrap_or(c.salle_id),
                m.jour.unwrap_or(c.jour),
                hd,
                hf,
            );
            (v, v != (c.salle_id, c.jour, c.heure_debut, c.heure_fin))
        };
        let (salle, hf) = {
            let ((s, _, _, f), _) = visee(ref_);
            (s, f)
        };
        let intitule = match m.intitule.as_deref() {
            Some(t) => Some(nettoyer(t, 200, "intitulé : 1 à 200 caractères")?)
                .filter(|t| *t != ref_.intitule),
            None => None,
        };
        let matiere = m
            .matiere
            .as_deref()
            .map(|t| facultatif(Some(t), 80, "matière : 80 caractères au plus"))
            .transpose()?
            .filter(|t| *t != ref_.matiere);
        let classe = m
            .classe
            .as_deref()
            .map(|t| facultatif(Some(t), 80, "classe : 80 caractères au plus"))
            .transpose()?
            .filter(|t| *t != ref_.classe);
        let commentaire = m
            .commentaire
            .as_deref()
            .map(|t| facultatif(Some(t), 1000, "commentaire : 1000 caractères au plus"))
            .transpose()?
            .filter(|t| *t != ref_.commentaire);
        // Nouveau bénéficiaire : `None` = inchangé ; le demandeur lui-même = plus de bénéficiaire.
        let pour = match m.pour_user_id {
            None => None,
            Some(p) if ref_.pour_user_id == Some(p) => None,
            Some(p) if p.is_nil() || p == ref_.demandeur_user_id => Some(None),
            Some(p) => {
                self.exiger_beneficiaire(&mut tx, a, p, gestionnaire)
                    .await?;
                Some(Some(p))
            }
        };
        let ids: Vec<Uuid> = cibles.iter().map(|c| c.id).collect();
        // Salles d'arrivée, verrouillées dans un ordre fixe avant les contrôles.
        let salles: BTreeSet<Uuid> = cibles
            .iter()
            .map(&visee)
            .filter(|(_, deplacee)| *deplacee)
            .map(|((s, ..), _)| s)
            .collect();
        let mut regles = BTreeMap::new();
        for s in salles {
            sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 12))")
                .bind(s)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            let regle = self.regle_de(&mut tx, e, s).await?;
            regles.insert(s, regle);
        }
        let mut plages = Vec::new();
        for c in &cibles {
            let ((salle, jour, hd, hf), bouge) = visee(c);
            let (debut, fin, _) = instants(&mut tx, e, jour, Some(hd), jour, Some(hf)).await?;
            let mut conflit = None;
            if let (true, Some(regle)) = (bouge, regles.get(&salle)) {
                // Salle ouverte à la date visée, et réservable.
                let info = self.info_salle(&mut tx, e, salle, Some(jour)).await?;
                if regle.mode == "jamais" || !info.reservable {
                    return Err(EntDbError::ConflitDossier(
                        "cette salle n'est pas réservable",
                    ));
                }
                let creneau = Creneau {
                    salle,
                    jour,
                    hd,
                    hf,
                    debut,
                    fin,
                };
                conflit = self
                    .conflit_occurrence(a, &mut tx, regle, &creneau, gestionnaire, &ids)
                    .await?;
            }
            plages.push((jour, debut, fin, conflit));
        }
        let rapport: Vec<OccurrenceReservation> = cibles
            .iter()
            .zip(&plages)
            .map(|(c, p)| OccurrenceReservation {
                jour: p.0,
                reservation_id: Some(c.id),
                statut: Some(c.statut.clone()),
                conflit: p.3.clone(),
            })
            .collect();
        if plages.iter().any(|p| p.3.is_some()) {
            return Ok(RapportReservation {
                ecrit: false,
                occurrences: rapport
                    .into_iter()
                    .map(|o| OccurrenceReservation {
                        reservation_id: None,
                        statut: None,
                        ..o
                    })
                    .collect(),
            });
        }
        // Déplacée dans une salle « sur validation » : la demande repart chez le valideur.
        let direct = |r: &RegleLieu| {
            r.mode != "sur_validation" || gestionnaire || r.valideur_user_id == Some(a.user_id)
        };
        let mut a_valider: Option<Uuid> = None;
        let mut rapport = rapport;
        for (i, (c, p)) in cibles.iter().zip(&plages).enumerate() {
            let ((salle, ..), bouge) = visee(c);
            let statut = match regles.get(&salle).filter(|_| bouge) {
                None => c.statut.clone(),
                Some(r) if direct(r) => "confirmee".to_string(),
                Some(r) => {
                    a_valider = a_valider.or(r.valideur_user_id);
                    "demandee".to_string()
                }
            };
            let res = sqlx::query(
                "UPDATE ent_agenda_reservation
                    SET salle_id = $3, debut = $4, fin = $5, statut = $6,
                        intitule = COALESCE($7, intitule),
                        matiere = CASE WHEN $8 THEN $9 ELSE matiere END,
                        classe = CASE WHEN $10 THEN $11 ELSE classe END,
                        commentaire = CASE WHEN $12 THEN $13 ELSE commentaire END,
                        pour_user_id = CASE WHEN $14 THEN $15 ELSE pour_user_id END,
                        version = version + 1, updated_at = now()
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(e)
            .bind(c.id)
            .bind(salle)
            .bind(p.1)
            .bind(p.2)
            .bind(&statut)
            .bind(&intitule)
            .bind(matiere.is_some())
            .bind(matiere.clone().flatten())
            .bind(classe.is_some())
            .bind(classe.clone().flatten())
            .bind(commentaire.is_some())
            .bind(commentaire.clone().flatten())
            .bind(pour.is_some())
            .bind(pour.flatten())
            .execute(&mut *tx)
            .await;
            if let Err(err) = res {
                if let sqlx::Error::Database(d) = &err {
                    if d.code().as_deref() == Some("23P01") {
                        return Err(EntDbError::ConflitDossier(
                            "cette salle vient d'être réservée",
                        ));
                    }
                }
                return Err(db(err));
            }
            sqlx::query(
                "INSERT INTO ent_agenda_reservation_fait (id, etablissement_id, reservation_id, fait, par_user_id)
                 VALUES ($1,$2,$3,'modifiee',$4)",
            )
            .bind(Uuid::new_v4())
            .bind(e)
            .bind(c.id)
            .bind(a.user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            rapport[i].statut = Some(statut);
        }
        let evt = tx
            .publier(MetierEventDraft {
                etablissement_id: e,
                type_name: "agenda.lieu_modifie".to_string(),
                aggregate: AggregateKind::AgendaReservation,
                aggregate_id: id,
                eleve_id: None,
                payload: json!({ "reservation_id": id, "salle_id": salle, "nb": cibles.len() }),
                actor_user_id: Some(a.user_id.to_string()),
            })
            .await?;
        let dates: Vec<(NaiveDate, NaiveTime)> = cibles
            .iter()
            .zip(&plages)
            .map(|(c, p)| (p.0, visee(c).0 .2))
            .collect();
        let (libelle_salle,): (String,) =
            sqlx::query_as("SELECT libelle FROM ent_salle WHERE etablissement_id = $1 AND id = $2")
                .bind(e)
                .bind(salle)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        let matiere_finale = matiere.clone().unwrap_or_else(|| ref_.matiere.clone());
        let classe_finale = classe.clone().unwrap_or_else(|| ref_.classe.clone());
        let detail = precisions(
            intitule.as_deref().unwrap_or(&ref_.intitule),
            matiere_finale.as_deref(),
            classe_finale.as_deref(),
        );
        let (auteur,): (Option<String>,) =
            sqlx::query_as("SELECT display_name FROM ent_user WHERE id = $1")
                .bind(a.user_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        let corps = format!(
            "Réservation modifiée par {} {detail} : {libelle_salle}, {} (jusqu'à {}).",
            auteur.as_deref().unwrap_or("un collègue"),
            liste_dates(&dates),
            hf.format("%H:%M"),
        );
        let mut a_prevenir: BTreeSet<Uuid> = [
            Some(ref_.demandeur_user_id),
            ref_.pour_user_id,
            pour.flatten(),
        ]
        .into_iter()
        .flatten()
        .filter(|u| *u != a.user_id)
        .collect();
        if partie && reglage(&mut tx, e, "salles.confirmation_demandeur").await? {
            a_prevenir.insert(a.user_id);
        }
        for u in a_prevenir {
            notifier_personne(
                &mut tx,
                EnvoiAPlanifier {
                    etablissement_id: e,
                    user_id: u,
                    kind: "agenda_lieu_modifie",
                    titre: "Réservation modifiée",
                    corps: &corps,
                    eleve_id: None,
                    notification_id: None,
                    source_type: "evenement",
                    source_id: id,
                    cle_dedup: format!("lieu:{id}:modifie:{}", evt.id),
                    droit_requis: None,
                    regroupable: false,
                    canaux_voulus: &["email", "push"],
                },
                evt.id,
                Utc::now(),
            )
            .await?;
        }
        if let Some(valideur) = a_valider {
            notifier_personne(
                &mut tx,
                EnvoiAPlanifier {
                    etablissement_id: e,
                    user_id: valideur,
                    kind: "agenda_lieu_demande",
                    titre: "Demande de salle à valider",
                    corps: &corps,
                    eleve_id: None,
                    notification_id: None,
                    source_type: "evenement",
                    source_id: id,
                    cle_dedup: format!("lieu:{id}:demande:{}", evt.id),
                    droit_requis: None,
                    regroupable: false,
                    canaux_voulus: &["push"],
                },
                evt.id,
                Utc::now(),
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(RapportReservation {
            ecrit: true,
            occurrences: rapport,
        })
    }

    // ───── Valider ou refuser (AGD-236) ────────────────────────────────────────────────────────

    pub async fn agenda_decider_reservation(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        d: DecisionReservation,
    ) -> Result<(), EntDbError> {
        self.exiger_lieu(a, Action::AgendaLieuxLire).await?;
        let e = a.etablissement_id;
        let motif = d
            .motif
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map(str::to_string);
        if !d.accepter && motif.is_none() {
            return Err(invalide(
                "un motif est obligatoire pour refuser une demande",
            ));
        }
        if motif.as_deref().is_some_and(|m| m.chars().count() > 300) {
            return Err(invalide("motif trop long"));
        }
        let valideur_general = self
            .a_action_etablissement(e, a.user_id, a.role, Action::AgendaLieuxValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let r: Option<(Uuid, String, Uuid)> = sqlx::query_as(
            "SELECT demandeur_user_id, statut, salle_id FROM ent_agenda_reservation
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(e)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (demandeur, statut, salle) = r.ok_or_else(introuvable)?;
        let regle = self.regle_de(&mut tx, e, salle).await?;
        if regle.valideur_user_id != Some(a.user_id) && !valideur_general {
            return Err(introuvable());
        }
        if statut != "demandee" {
            return Err(EntDbError::ConflitDossier("cette demande est déjà traitée"));
        }
        let nouveau = if d.accepter { "confirmee" } else { "refusee" };
        sqlx::query(
            "UPDATE ent_agenda_reservation SET statut = $3, decide_par_user_id = $4, decide_le = now(),
                    motif_decision = $5, version = version + 1, updated_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(id)
        .bind(nouveau)
        .bind(a.user_id)
        .bind(&motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_agenda_reservation_fait (id, etablissement_id, reservation_id, fait, par_user_id, motif_public)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(e)
        .bind(id)
        .bind(nouveau)
        .bind(a.user_id)
        .bind(&motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let evt = tx
            .publier(MetierEventDraft {
                etablissement_id: e,
                type_name: "agenda.lieu_decide".to_string(),
                aggregate: AggregateKind::AgendaReservation,
                aggregate_id: id,
                eleve_id: None,
                payload: json!({ "reservation_id": id, "accepter": d.accepter }),
                actor_user_id: Some(a.user_id.to_string()),
            })
            .await?;
        let corps = format!(
            "Votre demande de salle est {}.{}",
            if d.accepter { "acceptée" } else { "refusée" },
            motif
                .as_deref()
                .map(|m| format!(" Motif : {m}."))
                .unwrap_or_default()
        );
        notifier_personne(
            &mut tx,
            EnvoiAPlanifier {
                etablissement_id: e,
                user_id: demandeur,
                kind: "agenda_lieu_decide",
                titre: "Décision sur votre demande de salle",
                corps: &corps,
                eleve_id: None,
                notification_id: None,
                source_type: "evenement",
                source_id: id,
                // Une réservation déplacée revient chez le valideur : chaque décision est annoncée.
                cle_dedup: format!("lieu:{id}:decide:{}", evt.id),
                droit_requis: None,
                regroupable: false,
                canaux_voulus: &["email", "push"],
            },
            evt.id,
            Utc::now(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ───── D-058 : le cours prime ─────────────────────────────────────────────────────────────

    /// Les réservations à venir dont le créneau est **de nouveau occupé par un cours** (remplaçant nommé,
    /// cours rétabli) **tombent** : statut `tombee`, fait au fil, demandeur prévenu avec le motif public
    /// (« le cours de 4B est rétabli ») et des salles de rechange. Idempotent ; lancé avec les rappels.
    /// Retourne le nombre de réservations tombées.
    pub async fn agenda_reviser_reservations_edt(
        &self,
        maintenant: DateTime<Utc>,
        etablissement: Option<Uuid>,
    ) -> Result<usize, EntDbError> {
        let etabs = match etablissement {
            Some(e) => vec![e],
            None => crate::tenant_tx::etablissements_systeme(
                self.pool(),
                crate::tenant_tx::ContexteSysteme::JobPlanifie("reservations_lieux"),
            )
            .await
            .map_err(db)?,
        };
        let mut total = 0;
        for e in etabs {
            let sys = acteur_systeme(e);
            let tz = tz_sql("$1");
            let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
            let lignes: Vec<(
                Uuid,
                Uuid,
                Uuid,
                Option<Uuid>,
                NaiveDate,
                NaiveTime,
                NaiveTime,
                String,
            )> = sqlx::query_as(&format!(
                "SELECT r.id, r.salle_id, r.demandeur_user_id, r.pour_user_id,
                        (r.debut AT TIME ZONE {tz})::date, (r.debut AT TIME ZONE {tz})::time,
                        (r.fin AT TIME ZONE {tz})::time, s.libelle
                   FROM ent_agenda_reservation r
                   JOIN ent_salle s ON s.etablissement_id = r.etablissement_id AND s.id = r.salle_id
                  WHERE r.etablissement_id = $1 AND r.statut IN ('demandee', 'confirmee')
                    AND r.debut > $2 AND r.debut < $2 + interval '62 days'
                  ORDER BY r.debut LIMIT 2000"
            ))
            .bind(e)
            .bind(maintenant)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            drop(tx);
            for (id, salle, demandeur, pour, jour, hd, hf, libelle) in lignes {
                let occ = self.edt_occupation_lieu(&sys, salle, jour, jour).await?;
                let Some(o) = occ.iter().find(|o| o.heure_debut < hf && hd < o.heure_fin) else {
                    continue;
                };
                let motif = format!("le cours de {} est rétabli dans cette salle", o.classe);
                let alternatives: Vec<String> = self
                    .agenda_rechercher_salles(
                        &sys,
                        RechercheSalle {
                            jour,
                            heure_debut: hd,
                            heure_fin: hf,
                            capacite_min: None,
                            type_salle: None,
                        },
                    )
                    .await
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|s| s.salle_id != salle)
                    .take(3)
                    .map(|s| s.libelle)
                    .collect();
                let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
                let n = sqlx::query(
                    "UPDATE ent_agenda_reservation SET statut = 'tombee', motif_decision = $3,
                            version = version + 1, updated_at = now()
                      WHERE etablissement_id = $1 AND id = $2 AND statut IN ('demandee', 'confirmee')",
                )
                .bind(e)
                .bind(id)
                .bind(&motif)
                .execute(&mut *tx)
                .await
                .map_err(db)?
                .rows_affected();
                if n == 0 {
                    continue;
                }
                sqlx::query(
                    "INSERT INTO ent_agenda_reservation_fait (id, etablissement_id, reservation_id, fait, motif_public)
                     VALUES ($1,$2,$3,'tombee',$4)",
                )
                .bind(Uuid::new_v4())
                .bind(e)
                .bind(id)
                .bind(&motif)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                let evt = tx
                    .publier(MetierEventDraft {
                        etablissement_id: e,
                        type_name: "agenda.lieu_en_conflit".to_string(),
                        aggregate: AggregateKind::AgendaReservation,
                        aggregate_id: id,
                        eleve_id: None,
                        payload: json!({ "reservation_id": id }),
                        actor_user_id: None,
                    })
                    .await?;
                let corps = format!(
                    "Votre réservation de {libelle} le {} de {} à {} est annulée : {motif}.{}",
                    jour.format("%d/%m/%Y"),
                    hd.format("%H:%M"),
                    hf.format("%H:%M"),
                    if alternatives.is_empty() {
                        String::new()
                    } else {
                        format!(
                            " Salles libres sur ce créneau : {}.",
                            alternatives.join(", ")
                        )
                    }
                );
                for u in [Some(demandeur), pour]
                    .into_iter()
                    .flatten()
                    .collect::<BTreeSet<_>>()
                {
                    notifier_personne(
                        &mut tx,
                        EnvoiAPlanifier {
                            etablissement_id: e,
                            user_id: u,
                            kind: "agenda_lieu_tombee",
                            titre: "Réservation annulée : le cours est rétabli",
                            corps: &corps,
                            eleve_id: None,
                            notification_id: None,
                            source_type: "evenement",
                            source_id: id,
                            cle_dedup: format!("lieu:{id}:tombee"),
                            droit_requis: None,
                            regroupable: false,
                            canaux_voulus: &["email", "push"],
                        },
                        evt.id,
                        maintenant,
                    )
                    .await?;
                }
                tx.commit().await.map_err(db)?;
                total += 1;
            }
        }
        Ok(total)
    }

    // ───── AG2 : disponibilités calculées (libre / occupé), créneau commun ─────────────────────

    /// Libre / occupé de personnes sur un créneau, **sans motif** (R-AG6). Les personnels de santé et du
    /// social ne sont jamais détaillés (R-AG37 : l'occupation désignerait des élèves) : `non_communique`.
    /// L'occupation vient de l'emploi du temps réel (port du socle 10), jamais d'une copie.
    pub async fn agenda_libre_occupe(
        &self,
        a: &Acteur<'_>,
        personnes: &[Uuid],
        jour: NaiveDate,
        debut: NaiveTime,
        fin: NaiveTime,
    ) -> Result<Vec<DisponibilitePersonne>, EntDbError> {
        self.exiger_action_etab(
            a.etablissement_id,
            a.user_id,
            a.role,
            Action::AgendaLireStructure,
        )
        .await?;
        if fin <= debut {
            return Err(invalide("la fin doit suivre le début"));
        }
        if personnes.is_empty() || personnes.len() > 60 {
            return Err(invalide("de 1 à 60 personnes"));
        }
        let e = a.etablissement_id;
        let mut c = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let rows: Vec<(Uuid, Option<String>, String)> = sqlx::query_as(
            "SELECT m.user_id, u.display_name, m.role FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
              WHERE m.etablissement_id = $1 AND m.user_id = ANY($2) AND m.etat = 'ouvert'
                AND m.role NOT IN ('parent', 'eleve')",
        )
        .bind(e)
        .bind(personnes)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        drop(c);
        let mut out = Vec::new();
        for (u, nom, role) in rows {
            if matches!(Role::parse(&role), Some(Role::Infirmerie | Role::Psy)) {
                out.push(DisponibilitePersonne {
                    user_id: u,
                    nom,
                    etat: "non_communique".into(),
                });
                continue;
            }
            let libres = self
                .edt_plages_libres(
                    a,
                    RessourcePlan::Intervenant(u),
                    jour,
                    jour,
                    (fin - debut).num_minutes().max(1),
                )
                .await?;
            let occupations = self.occupations_agenda(e, u, jour, jour).await?;
            let libres = retirer_occupations(libres, &occupations, fin - debut);
            // Suivi social (socle 36, SOC-221) : un entretien réservé compte comme « occupé », sans motif.
            let tz = crate::agenda::tz_sql("$1");
            let mut c = TenantTx::begin(self.pool(), e).await.map_err(db)?;
            let (du_ts, au_ts): (DateTime<Utc>, DateTime<Utc>) = sqlx::query_as(&format!(
                "SELECT ($2::date + $3::time) AT TIME ZONE {tz}, ($2::date + $4::time) AT TIME ZONE {tz}"
            ))
            .bind(e)
            .bind(jour)
            .bind(debut)
            .bind(fin)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            drop(c);
            let libre = self.so9_occupation(e, u, du_ts, au_ts).await?.is_empty()
                && libres.iter().any(|p| p.debut <= debut && fin <= p.fin);
            out.push(DisponibilitePersonne {
                user_id: u,
                nom,
                etat: if libre { "libre" } else { "occupe" }.into(),
            });
        }
        out.sort_by(|x, y| x.nom.cmp(&y.nom));
        Ok(out)
    }

    /// Les cours à l'emploi du temps d'une personne (assurés ou en remplacement) un jour donné.
    pub(crate) async fn occupations_cours(&self, e: Uuid, u: Uuid, jour: NaiveDate) -> Result<Vec<Occupation>, EntDbError> {
        let mut c = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let l: Vec<(NaiveTime, NaiveTime)> = sqlx::query_as(
            "SELECT s.heure_debut, s.heure_fin FROM ent_edt_seance s
              WHERE s.etablissement_id = $1 AND s.jour = $2 AND s.etat IN ('prevue', 'modifiee', 'ajoutee')
                AND (s.prof_user_id = $3 OR s.remplacant_user_id = $3)",
        )
        .bind(e)
        .bind(jour)
        .bind(u)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        Ok(l.into_iter().map(|(d, f)| (jour.and_time(d), jour.and_time(f))).collect())
    }

    /// Ce qui occupe une personne dans l'agenda, hors emploi du temps : ses rendez-vous confirmés, les événements
    /// publiés qu'elle organise ou auxquels elle n'a pas répondu non, ses réservations de salle. Jamais le motif.
    pub(crate) async fn occupations_agenda(
        &self,
        e: Uuid,
        u: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<Occupation>, EntDbError> {
        let tz = tz_sql("$1");
        let sql = format!(
            "SELECT (x.debut AT TIME ZONE {tz}), (x.fin AT TIME ZONE {tz}) FROM (
                SELECT r.debut, r.fin FROM ent_agenda_rdv r
                 WHERE r.etablissement_id = $1 AND r.statut = 'confirme' AND r.debut IS NOT NULL AND (r.hote_user_id = $2
                    OR EXISTS (SELECT 1 FROM ent_agenda_rdv_participant q WHERE q.etablissement_id = $1 AND q.rdv_id = r.id
                               AND q.user_id = $2 AND q.retire_le IS NULL AND NOT q.informe_seulement))
                UNION ALL
                SELECT c.debut, c.fin FROM ent_creneau_rdv c
                 WHERE c.etablissement_id = $1 AND c.statut = 'reserve' AND c.enseignant_user_id = $2
                UNION ALL
                SELECT v.debut, v.fin FROM ent_agenda_evenement v
                 WHERE v.etablissement_id = $1 AND v.statut = 'publie' AND v.type_code <> 'feuille_semaine'
                   AND (v.organisateur_user_id = $2 OR EXISTS (SELECT 1 FROM ent_agenda_participant p
                        WHERE p.etablissement_id = $1 AND p.evenement_id = v.id AND p.user_id = $2 AND p.reponse <> 'non'))
                UNION ALL
                SELECT s.debut, s.fin FROM ent_agenda_reservation s
                 WHERE s.etablissement_id = $1 AND s.statut = 'confirmee' AND COALESCE(s.pour_user_id, s.demandeur_user_id) = $2
                UNION ALL
                SELECT (g::date + o.heure_debut) AT TIME ZONE {tz}, (g::date + o.heure_fin) AT TIME ZONE {tz}
                  FROM ent_agenda_occupe o, generate_series($3::date, $4::date, interval '1 day') g
                 WHERE o.etablissement_id = $1 AND o.user_id = $2
                   AND (o.jour = g::date OR o.jour_semaine = EXTRACT(isodow FROM g)::int)
             ) x
             WHERE (x.debut AT TIME ZONE {tz})::date <= $4 AND (x.fin AT TIME ZONE {tz})::date >= $3"
        );
        let mut c = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let l: Vec<Occupation> = sqlx::query_as(&sql)
            .bind(e)
            .bind(u)
            .bind(du)
            .bind(au)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
        Ok(l)
    }

    /// Créneau commun : plages où **toutes** les personnes (hors santé et social) sont libres d'après
    /// l'emploi du temps réel, d'au moins `duree_min` minutes, sur une plage bornée.
    pub async fn agenda_creneau_commun(
        &self,
        a: &Acteur<'_>,
        personnes: &[Uuid],
        du: NaiveDate,
        au: NaiveDate,
        duree_min: i64,
    ) -> Result<Vec<PlageCommune>, EntDbError> {
        self.exiger_action_etab(
            a.etablissement_id,
            a.user_id,
            a.role,
            Action::AgendaLireStructure,
        )
        .await?;
        if personnes.len() < 2 || personnes.len() > 20 || !(5..=480).contains(&duree_min) {
            return Err(invalide("de 2 à 20 personnes, durée de 5 à 480 minutes"));
        }
        if au < du || (au - du).num_days() >= 28 {
            return Err(invalide("plage invalide : 28 jours au plus"));
        }
        let e = a.etablissement_id;
        let mut c = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_membership WHERE etablissement_id = $1 AND user_id = ANY($2)
                AND etat = 'ouvert' AND role NOT IN ('parent', 'eleve', 'infirmerie', 'psy')",
        )
        .bind(e)
        .bind(personnes)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
        drop(c);
        if n as usize != personnes.iter().collect::<BTreeSet<_>>().len() {
            return Err(invalide(
                "personnes inconnues ou dont l'occupation n'est pas communicable",
            ));
        }
        let mut par_personne: Vec<Vec<crate::edt_ports::PlageLibre>> = Vec::new();
        for u in personnes {
            let libres = self
                .edt_plages_libres(a, RessourcePlan::Intervenant(*u), du, au, duree_min)
                .await?;
            let occupations = self.occupations_agenda(e, *u, du, au).await?;
            par_personne.push(retirer_occupations(libres, &occupations, Duration::minutes(duree_min)));
        }
        let mut out = Vec::new();
        let mut j = du;
        while j <= au {
            let listes: Vec<Vec<(NaiveTime, NaiveTime)>> = par_personne
                .iter()
                .map(|v| {
                    v.iter()
                        .filter(|p| p.jour == j)
                        .map(|p| (p.debut, p.fin))
                        .collect()
                })
                .collect();
            for (debut, fin) in intersection_plages(&listes, Duration::minutes(duree_min)) {
                out.push(PlageCommune {
                    jour: j,
                    debut,
                    fin,
                });
            }
            j += Duration::days(1);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_rendez_vous_coupe_la_plage_libre() {
        let j = NaiveDate::from_ymd_opt(2027, 3, 4).unwrap();
        let h = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        let libres = vec![crate::edt_ports::PlageLibre { jour: j, debut: h(8, 0), fin: h(12, 0) }];
        let pris = [(j.and_time(h(9, 0)), j.and_time(h(10, 0))), (j.and_time(h(11, 45)), j.and_time(h(13, 0)))];
        let r = retirer_occupations(libres, &pris, Duration::minutes(60));
        assert_eq!(
            r.iter().map(|p| (p.debut, p.fin)).collect::<Vec<_>>(),
            vec![(h(8, 0), h(9, 0)), (h(10, 0), h(11, 45))]
        );
    }

    fn t(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    #[test]
    fn intersection_des_plages_libres() {
        let a = vec![(t(8, 0), t(12, 0)), (t(14, 0), t(17, 0))];
        let b = vec![(t(9, 0), t(10, 0)), (t(11, 0), t(15, 0))];
        let r = intersection_plages(&[a.clone(), b.clone()], Duration::minutes(30));
        assert_eq!(
            r,
            vec![
                (t(9, 0), t(10, 0)),
                (t(11, 0), t(12, 0)),
                (t(14, 0), t(15, 0))
            ]
        );
        // Durée minimale : la plage de 14 h à 15 h tient 60 minutes, pas 90.
        assert_eq!(intersection_plages(&[a, b], Duration::minutes(90)), vec![]);
        assert_eq!(intersection_plages(&[], Duration::minutes(5)), vec![]);
    }

    #[test]
    fn lignes_par_defaut_depuis_8_h_30() {
        let l = creneaux_par_defaut(t(8, 30));
        assert_eq!(l.first().map(|c| c.heure_fin), Some(t(9, 30)));
        assert_eq!(l.last().map(|c| c.heure_debut), Some(t(17, 30)));
        assert_eq!(l.len(), 10);
        assert!(creneaux_par_defaut(t(23, 0)).is_empty());
    }

    #[test]
    fn messages_avec_toutes_les_dates() {
        let j = |d| NaiveDate::from_ymd_opt(2026, 12, d).unwrap();
        assert_eq!(liste_dates(&[(j(7), t(14, 0))]), "le 07/12/2026 à 14:00");
        assert_eq!(
            liste_dates(&[(j(7), t(14, 0)), (j(14), t(14, 0))]),
            "aux 2 dates suivantes : 07/12/2026 à 14:00, 14/12/2026 à 14:00"
        );
        assert_eq!(precisions("Atelier", None, None), "(Atelier)");
        assert_eq!(
            precisions("Atelier", Some("Maths"), Some("4B")),
            "(Atelier ; matière : Maths ; classe : 4B)"
        );
    }

    #[test]
    fn dates_de_serie_par_jours_et_intervalle() {
        let lundi = NaiveDate::from_ymd_opt(2026, 11, 16).unwrap();
        let d = dates_serie(lundi, &[1, 3], 1, lundi + Duration::days(13));
        assert_eq!(d.len(), 4, "{d:?}");
        let toutes_les_deux = dates_serie(lundi, &[1], 2, lundi + Duration::days(28));
        assert_eq!(
            toutes_les_deux,
            vec![
                lundi,
                lundi + Duration::days(14),
                lundi + Duration::days(28)
            ]
        );
        assert!(
            dates_serie(lundi, &[1], 1, lundi + Duration::days(900)).len() > SERIE_RESERVATION_MAX
        );
    }
}
