//! Socle 43, PS5 et PS10 : transport adapté, export pour l'autorité organisatrice, alerte « dernier car » rapportée à
//! la fin des cours et des activités, covoiturage entre familles, fil d'information et indicateurs (migrations 7310
//! et 7312). Droits existants `periscolaire.*` / `transport.*`.
//!
//! Garanties : aucun motif médical pour le transport adapté ; aucun nom d'élève dans une notification ; le covoiturage
//! ne désigne aucun élève, ne demande aucune adresse, exige le consentement et la réciprocité, écarte tout compte visé
//! par une interdiction et les comptes qui partagent un enfant (parents séparés) ; les noms des deux familles ne sont
//! rendus qu'après accord.

use std::collections::HashMap;

use chrono::{Datelike, Duration, NaiveDate, NaiveTime};
use ent_auth::Action;
use ent_types::periscolaire_services::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::dossier_personnes::aujourdhui_tx;
use crate::periscolaire::{journal_tx, libelles_eleves_tx};
use crate::periscolaire_suites::prevenir_familles_tx;
use crate::personnels::{conflit, db, ecriture, introuvable, invalide};
use crate::portes_ouvertes::ligne_csv;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const ORGANISATEURS: [&str; 5] = ["region", "departement", "commune", "etablissement", "autre"];
const VEHICULES: [&str; 4] = ["taxi", "vehicule_adapte", "famille_indemnisee", "autre"];
/// Temps laissé à l'élève pour rejoindre son car après la fin des cours.
const MARGE_DERNIER_CAR_MIN: i64 = 5;
/// Mots qui trahissent une adresse dans la zone de covoiturage.
const MOTS_ADRESSE: [&str; 9] = [
    "rue",
    "avenue",
    "boulevard",
    "impasse",
    "allee",
    "allée",
    "chemin",
    "bis",
    "lotissement",
];

fn jours_valides(j: &[i16]) -> bool {
    let mut vus = std::collections::HashSet::new();
    !j.is_empty() && j.len() <= 7 && j.iter().all(|d| (1..=7).contains(d) && vus.insert(*d))
}

/// Quartier ou commune : 2 à 60 caractères, aucun chiffre ni courriel, aucun mot de voirie.
pub(crate) fn zone_acceptable(zone: &str) -> bool {
    let z = zone.trim();
    let n = z.chars().count();
    (2..=60).contains(&n)
        && !z.chars().any(|c| c.is_numeric() || c == '@')
        && !z
            .to_lowercase()
            .split(|c: char| !c.is_alphabetic())
            .any(|m| MOTS_ADRESSE.contains(&m))
}

/// Dernier départ d'un élève : (heure, libellé de la ligne).
type Depart = (NaiveTime, String);

/// Les élèves dont la fin de journée (plus la marge) dépasse le dernier départ. `fins` : (heure, source).
pub(crate) fn derniers_cars_manques(
    departs: &HashMap<Uuid, Depart>,
    fins: &HashMap<Uuid, (NaiveTime, &'static str)>,
) -> Vec<(Uuid, NaiveTime, String, NaiveTime, &'static str)> {
    let marge = Duration::minutes(MARGE_DERNIER_CAR_MIN);
    let mut v: Vec<_> = departs
        .iter()
        .filter_map(|(e, (depart, ligne))| {
            let (fin, source) = fins.get(e)?;
            (fin.overflowing_add_signed(marge).0 > *depart)
                .then(|| (*e, *depart, ligne.clone(), *fin, *source))
        })
        .collect();
    v.sort_by(|a, b| (a.3, a.0).cmp(&(b.3, b.0)));
    v
}

fn garder_dernier(m: &mut HashMap<Uuid, Depart>, eleve: Uuid, heure: NaiveTime, ligne: String) {
    match m.get(&eleve) {
        Some((h, _)) if *h >= heure => {}
        _ => {
            m.insert(eleve, (heure, ligne));
        }
    }
}

async fn dernier_car_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<Vec<(Uuid, NaiveTime, String, NaiveTime, &'static str)>, EntDbError> {
    let wd = jour.weekday().number_from_monday() as i16;
    let cars: Vec<(Uuid, NaiveTime, String)> = sqlx::query_as(
        "SELECT b.eleve_id, r.heure_soir, l.libelle
           FROM ent_transport_abonnement b
           JOIN ent_transport_arret r ON r.etablissement_id = b.etablissement_id AND r.id = b.arret_descente_id
           JOIN ent_transport_ligne l ON l.etablissement_id = b.etablissement_id AND l.id = b.ligne_id
          WHERE b.etablissement_id = $1 AND b.du <= $2 AND (b.au IS NULL OR b.au >= $2) AND $3 = ANY(b.jours)
            AND r.heure_soir IS NOT NULL
         UNION ALL
         SELECT eleve_id, heure_depart, 'Transport adapté'
           FROM ent_transport_adapte
          WHERE etablissement_id = $1 AND du <= $2 AND (au IS NULL OR au >= $2) AND $3 = ANY(jours) AND heure_depart IS NOT NULL",
    )
    .bind(etab).bind(jour).bind(wd).fetch_all(&mut *conn).await.map_err(db)?;
    let mut departs = HashMap::new();
    for (e, h, l) in cars {
        garder_dernier(&mut departs, e, h, l);
    }
    if departs.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<Uuid> = departs.keys().copied().collect();
    let cours: Vec<(Uuid, NaiveTime)> = sqlx::query_as(
        "SELECT p.eleve_id, max(s.heure_fin)
           FROM ent_edt_seance s
           CROSS JOIN LATERAL ent_public_cours_jour(s.etablissement_id, s.jour, s.cours_id) p
          WHERE s.etablissement_id = $1 AND s.jour = $2 AND s.cours_id IS NOT NULL
            AND s.etat IN ('prevue', 'modifiee', 'ajoutee') AND p.eleve_id = ANY($3)
          GROUP BY p.eleve_id",
    )
    .bind(etab)
    .bind(jour)
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let activites: Vec<(Uuid, NaiveTime)> = sqlx::query_as(
        // Grille de l'inscription et présence ponctuelle (migration 7300) : seuls les jours où l'élève reste comptent.
        "SELECT i.eleve_id, max(a.heure_fin)
           FROM ent_per_inscription i
           JOIN ent_per_activite a ON a.etablissement_id = i.etablissement_id AND a.id = i.activite_id
           JOIN ent_per_seance s ON s.etablissement_id = a.etablissement_id AND s.activite_id = a.id
      LEFT JOIN ent_per_ponctuel o ON o.etablissement_id = s.etablissement_id AND o.seance_id = s.id
                AND o.eleve_id = i.eleve_id AND o.annule_le IS NULL
          WHERE i.etablissement_id = $1 AND s.jour = $2 AND s.etat <> 'annulee' AND i.etat = 'inscrit' AND i.eleve_id = ANY($3)
            AND coalesce(o.sens = 'present', i.jours_presence IS NULL OR $4 = ANY(i.jours_presence))
          GROUP BY i.eleve_id
         UNION ALL
         -- Un élève non inscrit qui reste exceptionnellement ce soir.
         SELECT o.eleve_id, max(a.heure_fin)
           FROM ent_per_ponctuel o
           JOIN ent_per_seance s ON s.etablissement_id = o.etablissement_id AND s.id = o.seance_id
           JOIN ent_per_activite a ON a.etablissement_id = s.etablissement_id AND a.id = s.activite_id
          WHERE o.etablissement_id = $1 AND s.jour = $2 AND s.etat <> 'annulee' AND o.sens = 'present' AND o.annule_le IS NULL
            AND o.eleve_id = ANY($3)
          GROUP BY o.eleve_id",
    )
    .bind(etab).bind(jour).bind(&ids).bind(wd).fetch_all(&mut *conn).await.map_err(db)?;
    let mut fins: HashMap<Uuid, (NaiveTime, &'static str)> =
        cours.into_iter().map(|(e, h)| (e, (h, "cours"))).collect();
    for (e, h) in activites {
        if fins.get(&e).is_none_or(|(f, _)| h > *f) {
            fins.insert(e, (h, "activite"));
        }
    }
    Ok(derniers_cars_manques(&departs, &fins))
}

#[derive(sqlx::FromRow)]
struct LigneAdapte {
    id: Uuid,
    eleve_id: Uuid,
    organisateur: String,
    vehicule: String,
    transporteur: String,
    telephone: String,
    reference_decision: String,
    jours: Vec<i16>,
    heure_arrivee: Option<NaiveTime>,
    heure_depart: Option<NaiveTime>,
    fauteuil: bool,
    accompagnateur: bool,
    du: NaiveDate,
    au: Option<NaiveDate>,
}

/// Comptes qui peuvent covoiturer : au moins un enfant sous leur autorité et aucune restriction en cours sur un lien.
async fn peut_covoiturer_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT coalesce(bool_or(autorite_parentale), false) AND NOT coalesce(bool_or(restreint), false)
           FROM ent_eleve_lien_rubrique WHERE rubrique = 'activites' AND etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab).bind(user).fetch_one(conn).await.map_err(db)
}

async fn exiger_covoitureur_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<(), EntDbError> {
    if peut_covoiturer_tx(conn, etab, user).await? {
        Ok(())
    } else {
        Err(EntDbError::Forbidden)
    }
}

/// Fragment SQL : le compte `$autre` peut être proposé au compte `$2` (établissement `$1`).
fn visible_sql(autre: &str) -> String {
    format!(
        "{autre} <> $2
         AND EXISTS (SELECT 1 FROM ent_eleve_lien_rubrique v WHERE v.rubrique = 'activites' AND v.etablissement_id = $1 AND v.user_id = {autre} AND v.autorite_parentale)
         AND NOT EXISTS (SELECT 1 FROM ent_eleve_lien_rubrique v WHERE v.rubrique = 'activites' AND v.etablissement_id = $1 AND v.user_id = {autre} AND v.restreint)
         AND NOT EXISTS (SELECT 1 FROM ent_eleve_lien m JOIN ent_eleve_lien o ON o.etablissement_id = m.etablissement_id AND o.eleve_id = m.eleve_id
                          WHERE m.etablissement_id = $1 AND m.user_id = $2 AND o.user_id = {autre})"
    )
}

type LigneContact = (
    Uuid,
    bool,
    String,
    String,
    String,
    Vec<i16>,
    Option<String>,
    Option<String>,
);

impl PgEnt {
    // ---- PS5 : transport adapté ------------------------------------------------------------------------------------

    pub async fn transports_adaptes_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<TransportAdapteDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::TransportLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let l: Vec<LigneAdapte> = sqlx::query_as(
            "SELECT id, eleve_id, organisateur, vehicule, transporteur, telephone, reference_decision, jours, heure_arrivee,
                    heure_depart, fauteuil, accompagnateur, du, au
               FROM ent_transport_adapte WHERE etablissement_id = $1 AND (au IS NULL OR au >= $2) ORDER BY du, id",
        )
        .bind(etab).bind(jour).fetch_all(&mut *tx).await.map_err(db)?;
        let noms = libelles_eleves_tx(
            &mut tx,
            etab,
            &l.iter().map(|x| x.eleve_id).collect::<Vec<_>>(),
        )
        .await?;
        Ok(l.into_iter()
            .map(|x| TransportAdapteDto {
                eleve_libelle: noms.get(&x.eleve_id).cloned().unwrap_or_default(),
                id: x.id,
                eleve_id: x.eleve_id,
                organisateur: x.organisateur,
                vehicule: x.vehicule,
                transporteur: x.transporteur,
                telephone: x.telephone,
                reference_decision: x.reference_decision,
                jours: x.jours,
                heure_arrivee: x.heure_arrivee,
                heure_depart: x.heure_depart,
                fauteuil: x.fauteuil,
                accompagnateur: x.accompagnateur,
                du: x.du,
                au: x.au,
            })
            .collect())
    }

    pub async fn creer_transport_adapte_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &TransportAdapteBody,
    ) -> Result<Uuid, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::TransportGerer)
            .await?;
        if !ORGANISATEURS.contains(&b.organisateur.as_str())
            || !VEHICULES.contains(&b.vehicule.as_str())
            || !jours_valides(&b.jours)
            || b.au.is_some_and(|a| a < b.du)
            || b.transporteur.chars().count() > 100
            || b.telephone.chars().count() > 20
            || b.reference_decision.chars().count() > 60
        {
            return Err(invalide(
                "Transport adapté invalide (organisateur, véhicule, jours, dates).",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(b.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        let id = Uuid::new_v4();
        let mut jours = b.jours.clone();
        jours.sort_unstable();
        sqlx::query(
            "INSERT INTO ent_transport_adapte (id, etablissement_id, eleve_id, organisateur, vehicule, transporteur, telephone,
                    reference_decision, jours, heure_arrivee, heure_depart, fauteuil, accompagnateur, du, au, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
        )
        .bind(id).bind(etab).bind(b.eleve_id).bind(&b.organisateur).bind(&b.vehicule).bind(b.transporteur.trim())
        .bind(b.telephone.trim()).bind(b.reference_decision.trim()).bind(&jours).bind(b.heure_arrivee).bind(b.heure_depart)
        .bind(b.fauteuil).bind(b.accompagnateur).bind(b.du).bind(b.au).bind(actor)
        .execute(&mut *tx).await.map_err(ecriture)?;
        journal_tx(
            &mut tx,
            etab,
            Some(b.eleve_id),
            "transport_adapte_cree",
            "Transport adapté enregistré",
            json!({ "id": id }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Fin à la date du jour (jamais de suppression).
    pub async fn clore_transport_adapte_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::TransportGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let r: Option<(Uuid,)> = sqlx::query_as(
            "UPDATE ent_transport_adapte SET au = least(au, greatest(du, $3)), clos_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND clos_le IS NULL RETURNING eleve_id",
        )
        .bind(etab)
        .bind(id)
        .bind(jour)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (eleve,) = r.ok_or_else(introuvable)?;
        journal_tx(
            &mut tx,
            etab,
            Some(eleve),
            "transport_adapte_clos",
            "Transport adapté clos",
            json!({ "id": id }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Fichier des abonnés (lignes et transports adaptés actifs aujourd'hui) d'une autorité organisatrice. Réservé à
    /// la gestion des transports ; chaque export est journalisé.
    pub async fn export_autorite_transport_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        organisateur: &str,
    ) -> Result<String, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::TransportGerer)
            .await?;
        if !ORGANISATEURS.contains(&organisateur) {
            return Err(invalide("Autorité organisatrice inconnue."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        type L = (
            String,
            String,
            String,
            String,
            Option<NaiveDate>,
            String,
            String,
            Vec<i16>,
            NaiveDate,
            Option<NaiveDate>,
        );
        let l: Vec<L> = sqlx::query_as(
            "SELECT l.code, l.libelle, coalesce(e.nom, ''), coalesce(e.prenom, ''), e.date_naissance, m.libelle, d.libelle, b.jours, b.du, b.au
               FROM ent_transport_abonnement b
               JOIN ent_transport_ligne l ON l.etablissement_id = b.etablissement_id AND l.id = b.ligne_id
               JOIN ent_transport_arret m ON m.etablissement_id = b.etablissement_id AND m.id = b.arret_montee_id
               JOIN ent_transport_arret d ON d.etablissement_id = b.etablissement_id AND d.id = b.arret_descente_id
               JOIN ent_eleve e ON e.etablissement_id = b.etablissement_id AND e.id = b.eleve_id
              WHERE b.etablissement_id = $1 AND l.organisateur = $2 AND (b.au IS NULL OR b.au >= $3)
             UNION ALL
             SELECT '', 'Transport adapté', coalesce(e.nom, ''), coalesce(e.prenom, ''), e.date_naissance, a.vehicule, a.reference_decision, a.jours, a.du, a.au
               FROM ent_transport_adapte a
               JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
              WHERE a.etablissement_id = $1 AND a.organisateur = $2 AND (a.au IS NULL OR a.au >= $3)
              ORDER BY 2, 3, 4",
        )
        .bind(etab).bind(organisateur).bind(jour).fetch_all(&mut *tx).await.map_err(db)?;
        let mut s = ligne_csv(&[
            "Code ligne",
            "Ligne",
            "Nom",
            "Prénom",
            "Naissance",
            "Montée (ou véhicule)",
            "Descente (ou décision)",
            "Jours",
            "Début",
            "Fin",
        ]);
        let n = l.len();
        for (code, ligne, nom, prenom, naissance, montee, descente, jours, du, au) in l {
            let date = |d: Option<NaiveDate>| {
                d.map(|d| d.format("%d/%m/%Y").to_string())
                    .unwrap_or_default()
            };
            let jours = jours
                .iter()
                .map(|j| j.to_string())
                .collect::<Vec<_>>()
                .join(" ");
            let (naissance, du, au) = (date(naissance), date(Some(du)), date(au));
            s += &ligne_csv(&[
                &code, &ligne, &nom, &prenom, &naissance, &montee, &descente, &jours, &du, &au,
            ]);
        }
        journal_tx(
            &mut tx,
            etab,
            None,
            "transport_export_autorite",
            "Export pour l'autorité organisatrice",
            json!({ "organisateur": organisateur, "lignes": n }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(s)
    }

    // ---- PS5 : dernier car ------------------------------------------------------------------------------------------

    pub async fn dernier_car_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        jour: Option<NaiveDate>,
    ) -> Result<Vec<DernierCarDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::TransportLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = match jour {
            Some(j) => j,
            None => aujourdhui_tx(&mut tx, etab).await?,
        };
        let l = dernier_car_tx(&mut tx, etab, jour).await?;
        let noms =
            libelles_eleves_tx(&mut tx, etab, &l.iter().map(|x| x.0).collect::<Vec<_>>()).await?;
        let prevenus: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT eleve_id FROM ent_transport_alerte WHERE etablissement_id = $1 AND jour = $2",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(eleve_id, depart, ligne_libelle, fin, source)| DernierCarDto {
                    eleve_libelle: noms.get(&eleve_id).cloned().unwrap_or_default(),
                    famille_prevenue: prevenus.iter().any(|p| p.0 == eleve_id),
                    eleve_id,
                    ligne_libelle,
                    depart,
                    fin,
                    source: source.to_string(),
                },
            )
            .collect())
    }

    /// Confirmation humaine : prévient les familles des élèves choisis, s'ils sont toujours concernés (une seule fois
    /// par élève et par jour).
    pub async fn prevenir_dernier_car_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PrevenirDernierCarBody,
    ) -> Result<PrevenusDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::TransportGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let aujourdhui = aujourdhui_tx(&mut tx, etab).await?;
        if b.jour < aujourdhui || b.jour > aujourdhui + Duration::days(30) {
            return Err(invalide(
                "Le jour d'une alerte va d'aujourd'hui à dans 30 jours.",
            ));
        }
        let (mut eleves, mut familles) = (0, 0);
        for (eleve, depart, _, fin, _) in dernier_car_tx(&mut tx, etab, b.jour).await? {
            if !b.eleve_ids.contains(&eleve) {
                continue;
            }
            let id = Uuid::new_v4();
            let neuve: Option<(Uuid,)> = sqlx::query_as(
                "INSERT INTO ent_transport_alerte (id, etablissement_id, eleve_id, jour, fin, depart, cree_par)
                 VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (etablissement_id, eleve_id, jour) DO NOTHING RETURNING id",
            )
            .bind(id).bind(etab).bind(eleve).bind(b.jour).bind(fin).bind(depart).bind(actor)
            .fetch_optional(&mut *tx).await.map_err(ecriture)?;
            if neuve.is_none() {
                continue;
            }
            let corps = format!(
                "Le {}, la journée de votre enfant se termine à {} et le dernier transport part à {}. Merci de prévoir son retour.",
                b.jour.format("%d/%m/%Y"), fin.format("%H:%M"), depart.format("%H:%M"),
            );
            let n = prevenir_familles_tx(
                &mut tx,
                etab,
                &[eleve],
                id,
                "transport.dernier_car",
                "Dernier car manqué",
                &corps,
            )
            .await?;
            sqlx::query("UPDATE ent_transport_alerte SET familles_prevenues = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab).bind(id).bind(n as i32).execute(&mut *tx).await.map_err(ecriture)?;
            eleves += 1;
            familles += n as i32;
        }
        journal_tx(
            &mut tx,
            etab,
            None,
            "transport_dernier_car",
            "Alerte dernier car",
            json!({ "jour": b.jour, "eleves": eleves }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(PrevenusDto {
            eleves,
            familles_prevenues: familles,
        })
    }

    // ---- PS10 : covoiturage -----------------------------------------------------------------------------------------

    pub async fn covoiturage_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<CovoiturageDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_covoitureur_tx(&mut tx, etab, actor).await?;
        type A = (Uuid, String, String, Vec<i16>, String, i16, Option<String>);
        let dto = |(id, role, sens, jours, zone, places, ma_demande): A| AnnonceCovoitDto {
            id,
            role,
            sens,
            jours,
            zone,
            places,
            ma_demande,
        };
        let mienne: Option<A> = sqlx::query_as(
            "SELECT id, role, sens, jours, zone, places, NULL::text FROM ent_covoit_annonce
              WHERE etablissement_id = $1 AND user_id = $2 AND retiree_le IS NULL",
        )
        .bind(etab)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let annonces: Vec<A> = if mienne.is_some() {
            sqlx::query_as(&format!(
                "SELECT a.id, a.role, a.sens, a.jours, a.zone, a.places,
                        (SELECT c.etat FROM ent_covoit_contact c WHERE c.etablissement_id = a.etablissement_id AND c.annonce_id = a.id AND c.demandeur_user_id = $2)
                   FROM ent_covoit_annonce a
                  WHERE a.etablissement_id = $1 AND a.retiree_le IS NULL AND {} ORDER BY a.zone, a.id LIMIT 200",
                visible_sql("a.user_id")
            ))
            .bind(etab).bind(actor).fetch_all(&mut *tx).await.map_err(db)?
        } else {
            Vec::new()
        };
        // Un accord n'est montré que tant que l'annonce est publiée et que l'autre compte reste proposable.
        let contacts: Vec<LigneContact> = sqlx::query_as(&format!(
            "SELECT c.id, a.user_id = $2, c.etat, a.zone, a.sens, a.jours,
                    CASE WHEN c.etat = 'accepte' THEN u.display_name END,
                    CASE WHEN c.etat = 'accepte' THEN u.email END
               FROM ent_covoit_contact c
               JOIN ent_covoit_annonce a ON a.etablissement_id = c.etablissement_id AND a.id = c.annonce_id
               JOIN ent_user u ON u.id = CASE WHEN a.user_id = $2 THEN c.demandeur_user_id ELSE a.user_id END
              WHERE c.etablissement_id = $1 AND (a.user_id = $2 OR c.demandeur_user_id = $2) AND a.retiree_le IS NULL AND {}
              ORDER BY c.cree_le, c.id",
            visible_sql("u.id")
        ))
        .bind(etab).bind(actor).fetch_all(&mut *tx).await.map_err(db)?;
        Ok(CovoiturageDto {
            mon_annonce: mienne.map(dto),
            annonces: annonces.into_iter().map(dto).collect(),
            contacts: contacts
                .into_iter()
                .map(
                    |(id, recue, etat, zone, sens, jours, nom, courriel)| ContactCovoitDto {
                        id,
                        recue,
                        etat,
                        zone,
                        sens,
                        jours,
                        nom,
                        courriel,
                    },
                )
                .collect(),
        })
    }

    /// Publie (ou remplace) mon annonce. Sans consentement explicite, rien n'est écrit.
    pub async fn publier_annonce_covoit_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        b: &AnnonceCovoitBody,
    ) -> Result<(), EntDbError> {
        if !b.consentement {
            return Err(invalide(
                "Votre accord pour être vu des autres familles participantes est nécessaire.",
            ));
        }
        if !["propose", "cherche"].contains(&b.role.as_str())
            || !["aller", "retour", "aller_retour"].contains(&b.sens.as_str())
            || !jours_valides(&b.jours)
            || !(1..=8).contains(&b.places)
        {
            return Err(invalide("Annonce invalide (rôle, trajet, jours, places)."));
        }
        if !zone_acceptable(&b.zone) {
            return Err(invalide(
                "Indiquez seulement un quartier ou une commune, jamais une adresse.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_covoitureur_tx(&mut tx, etab, actor).await?;
        let mut jours = b.jours.clone();
        jours.sort_unstable();
        // L'annonce existante est modifiée en place : les accords déjà donnés restent.
        let modifiee = sqlx::query(
            "UPDATE ent_covoit_annonce SET role = $3, sens = $4, jours = $5, zone = $6, places = $7, consenti_le = now()
              WHERE etablissement_id = $1 AND user_id = $2 AND retiree_le IS NULL",
        )
        .bind(etab).bind(actor).bind(&b.role).bind(&b.sens).bind(&jours).bind(b.zone.trim()).bind(b.places)
        .execute(&mut *tx).await.map_err(ecriture)?;
        if modifiee.rows_affected() == 0 {
            sqlx::query(
                "INSERT INTO ent_covoit_annonce (id, etablissement_id, user_id, role, sens, jours, zone, places)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(Uuid::new_v4()).bind(etab).bind(actor).bind(&b.role).bind(&b.sens).bind(&jours).bind(b.zone.trim()).bind(b.places)
            .execute(&mut *tx).await.map_err(ecriture)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Retrait du consentement : l'annonce et les coordonnées qu'elle avait ouvertes disparaissent.
    pub async fn retirer_annonce_covoit_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE ent_covoit_annonce SET retiree_le = now() WHERE etablissement_id = $1 AND user_id = $2 AND retiree_le IS NULL")
            .bind(etab).bind(actor).execute(&mut *tx).await.map_err(ecriture)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn demander_contact_covoit_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        annonce: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_covoitureur_tx(&mut tx, etab, actor).await?;
        let publie: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_covoit_annonce WHERE etablissement_id = $1 AND user_id = $2 AND retiree_le IS NULL)")
            .bind(etab).bind(actor).fetch_one(&mut *tx).await.map_err(db)?;
        if !publie {
            return Err(conflit("Publiez d'abord votre annonce."));
        }
        let autre: Option<(Uuid,)> = sqlx::query_as(&format!(
            "SELECT a.user_id FROM ent_covoit_annonce a WHERE a.etablissement_id = $1 AND a.id = $3 AND a.retiree_le IS NULL AND {}",
            visible_sql("a.user_id")
        ))
        .bind(etab).bind(actor).bind(annonce).fetch_optional(&mut *tx).await.map_err(db)?;
        let (autre,) = autre.ok_or_else(introuvable)?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_covoit_contact (id, etablissement_id, annonce_id, demandeur_user_id) VALUES ($1, $2, $3, $4)")
            .bind(id).bind(etab).bind(annonce).bind(actor).execute(&mut *tx).await
            .map_err(|e| match e {
                sqlx::Error::Database(ref d) if d.is_unique_violation() => conflit("Votre demande est déjà envoyée."),
                e => ecriture(e),
            })?;
        notifier_covoit_tx(
            &mut tx,
            etab,
            autre,
            id,
            "covoiturage.demande",
            "Demande de covoiturage",
            "Une famille souhaite covoiturer avec vous.",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn repondre_contact_covoit_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        contact: Uuid,
        b: &ReponseContactBody,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_covoitureur_tx(&mut tx, etab, actor).await?;
        let demandeur: Option<(Uuid,)> = sqlx::query_as(&format!(
            "SELECT c.demandeur_user_id FROM ent_covoit_contact c
               JOIN ent_covoit_annonce a ON a.etablissement_id = c.etablissement_id AND a.id = c.annonce_id
              WHERE c.etablissement_id = $1 AND c.id = $3 AND a.user_id = $2 AND a.retiree_le IS NULL AND c.etat = 'demande' AND {}
              FOR UPDATE OF c",
            visible_sql("c.demandeur_user_id")
        ))
        .bind(etab).bind(actor).bind(contact).fetch_optional(&mut *tx).await.map_err(db)?;
        let (demandeur,) = demandeur.ok_or_else(introuvable)?;
        sqlx::query("UPDATE ent_covoit_contact SET etat = $3, repondu_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(contact).bind(if b.accepter { "accepte" } else { "refuse" })
            .execute(&mut *tx).await.map_err(ecriture)?;
        if b.accepter {
            notifier_covoit_tx(
                &mut tx,
                etab,
                demandeur,
                contact,
                "covoiturage.accepte",
                "Covoiturage accepté",
                "Une famille a accepté votre demande de covoiturage.",
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ---- PS10 : fil d'information ------------------------------------------------------------------------------------

    /// Publie une information du service et la signale aux familles concernées (titre seul).
    pub async fn publier_info_service_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &InfoServiceBody,
    ) -> Result<Uuid, EntDbError> {
        let action = match b.service.as_str() {
            "periscolaire" => Action::PeriscolaireGerer,
            "transport" => Action::TransportGerer,
            _ => return Err(invalide("Service inconnu.")),
        };
        self.exiger_personnels(etab, actor, role, action).await?;
        let (titre, corps) = (b.titre.trim(), b.corps.trim());
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        if titre.is_empty()
            || titre.chars().count() > 120
            || corps.is_empty()
            || corps.chars().count() > 2000
            || b.jusquau < jour
            || b.jusquau > jour + Duration::days(366)
        {
            return Err(invalide(
                "Titre (120), texte (2 000) et date de fin à venir sont obligatoires.",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_service_info (id, etablissement_id, service, titre, corps, jusquau, cree_par) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(id).bind(etab).bind(&b.service).bind(titre).bind(corps).bind(b.jusquau).bind(actor)
            .execute(&mut *tx).await.map_err(ecriture)?;
        let eleves: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT DISTINCT eleve_id FROM ent_transport_abonnement WHERE $3 = 'transport' AND etablissement_id = $1 AND (au IS NULL OR au >= $2)
             UNION SELECT DISTINCT eleve_id FROM ent_transport_adapte WHERE $3 = 'transport' AND etablissement_id = $1 AND (au IS NULL OR au >= $2)
             UNION SELECT DISTINCT eleve_id FROM ent_per_inscription WHERE $3 = 'periscolaire' AND etablissement_id = $1 AND etat <> 'retire'",
        )
        .bind(etab).bind(jour).bind(&b.service).fetch_all(&mut *tx).await.map_err(db)?;
        let ids: Vec<Uuid> = eleves.into_iter().map(|x| x.0).collect();
        prevenir_familles_tx(
            &mut tx,
            etab,
            &ids,
            id,
            "service.information",
            "Information du service",
            titre,
        )
        .await?;
        journal_tx(
            &mut tx,
            etab,
            None,
            "service_information",
            "Information publiée",
            json!({ "id": id, "service": b.service }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn retirer_info_service_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let service: String = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query_scalar(
                "SELECT service FROM ent_service_info WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?
        };
        let action = if service == "transport" {
            Action::TransportGerer
        } else {
            Action::PeriscolaireGerer
        };
        self.exiger_personnels(etab, actor, role, action).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE ent_service_info SET retiree_le = now() WHERE etablissement_id = $1 AND id = $2 AND retiree_le IS NULL")
            .bind(etab).bind(id).execute(&mut *tx).await.map_err(ecriture)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Le fil en cours, pour le personnel.
    pub async fn infos_service_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<InfoServiceDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::TransportLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        infos_tx(&mut tx, etab, true, true).await
    }

    /// Le fil des familles : seulement les services que leurs enfants utilisent.
    pub async fn infos_service_famille_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<Vec<InfoServiceDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (transport, periscolaire): (bool, bool) = sqlx::query_as(
            "WITH enfants AS (SELECT DISTINCT eleve_id FROM ent_eleve_lien_rubrique
                               WHERE rubrique = 'activites' AND NOT restreint AND etablissement_id = $1 AND user_id = $2 AND autorite_parentale)
             SELECT EXISTS (SELECT 1 FROM ent_transport_abonnement t JOIN enfants e USING (eleve_id) WHERE t.etablissement_id = $1)
                 OR EXISTS (SELECT 1 FROM ent_transport_adapte t JOIN enfants e USING (eleve_id) WHERE t.etablissement_id = $1),
                    EXISTS (SELECT 1 FROM ent_per_inscription i JOIN enfants e USING (eleve_id) WHERE i.etablissement_id = $1 AND i.etat <> 'retire')",
        )
        .bind(etab).bind(actor).fetch_one(&mut *tx).await.map_err(db)?;
        infos_tx(&mut tx, etab, transport, periscolaire).await
    }

    // ---- PS10 : indicateurs ------------------------------------------------------------------------------------------

    /// Des nombres seulement (aucun élève désigné).
    pub async fn indicateurs_services_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<IndicateursServicesDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireLire)
            .await?;
        self.exiger_personnels(etab, actor, role, Action::TransportLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let a: (i64, i64, i64, i64, i64, i64) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM ent_per_activite WHERE etablissement_id = $1 AND etat IN ('ouverte', 'close') AND au >= $2),
               (SELECT coalesce(sum(places), 0)::bigint FROM ent_per_activite WHERE etablissement_id = $1 AND etat IN ('ouverte', 'close') AND au >= $2),
               (SELECT count(*) FROM ent_per_inscription WHERE etablissement_id = $1 AND etat = 'inscrit'),
               (SELECT count(*) FROM ent_per_inscription WHERE etablissement_id = $1 AND etat = 'attente'),
               (SELECT count(*) FROM ent_per_seance WHERE etablissement_id = $1 AND etat = 'tenue'),
               (SELECT count(*) FROM ent_per_seance WHERE etablissement_id = $1 AND etat = 'annulee')",
        )
        .bind(etab).bind(jour).fetch_one(&mut *tx).await.map_err(db)?;
        let p: (i64, i64) = sqlx::query_as("SELECT count(*) FILTER (WHERE statut = 'present'), count(*) FROM ent_per_presence WHERE etablissement_id = $1")
            .bind(etab).fetch_one(&mut *tx).await.map_err(db)?;
        let t: (i64, i64, i64, i64, i64) = sqlx::query_as(
            "SELECT
               (SELECT count(DISTINCT eleve_id) FROM ent_transport_abonnement WHERE etablissement_id = $1 AND du <= $2 AND (au IS NULL OR au >= $2)),
               (SELECT count(DISTINCT eleve_id) FROM ent_transport_adapte WHERE etablissement_id = $1 AND du <= $2 AND (au IS NULL OR au >= $2)),
               (SELECT count(*) FROM ent_transport_avis WHERE etablissement_id = $1 AND jour >= $2 - 30),
               (SELECT count(*) FROM ent_covoit_annonce WHERE etablissement_id = $1 AND retiree_le IS NULL),
               (SELECT count(*) FROM ent_covoit_contact WHERE etablissement_id = $1 AND etat = 'accepte')",
        )
        .bind(etab).bind(jour).fetch_one(&mut *tx).await.map_err(db)?;
        Ok(IndicateursServicesDto {
            activites_ouvertes: a.0,
            places_offertes: a.1,
            inscrits: a.2,
            en_attente: a.3,
            seances_tenues: a.4,
            seances_annulees: a.5,
            assiduite_pct: (p.1 > 0).then(|| p.0 * 100 / p.1),
            abonnes_transport: t.0,
            transports_adaptes: t.1,
            avis_30_jours: t.2,
            covoit_annonces: t.3,
            covoit_accords: t.4,
        })
    }
}

async fn notifier_covoit_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    source: Uuid,
    kind: &str,
    titre: &str,
    corps: &str,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_notification (id, etablissement_id, destinataire_user_id, kind, titre, corps, source_event_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (source_event_id, destinataire_user_id, kind) DO NOTHING",
    )
    .bind(Uuid::new_v4()).bind(etab).bind(user).bind(kind).bind(titre).bind(corps).bind(source)
    .execute(conn).await.map_err(db)?;
    Ok(())
}

async fn infos_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    transport: bool,
    periscolaire: bool,
) -> Result<Vec<InfoServiceDto>, EntDbError> {
    let jour = aujourdhui_tx(&mut *conn, etab).await?;
    let l: Vec<(
        Uuid,
        String,
        String,
        String,
        NaiveDate,
        chrono::DateTime<chrono::Utc>,
    )> = sqlx::query_as(
        "SELECT id, service, titre, corps, jusquau, cree_le FROM ent_service_info
          WHERE etablissement_id = $1 AND retiree_le IS NULL AND jusquau >= $2
            AND ((service = 'transport' AND $3) OR (service = 'periscolaire' AND $4))
          ORDER BY cree_le DESC LIMIT 50",
    )
    .bind(etab)
    .bind(jour)
    .bind(transport)
    .bind(periscolaire)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(
            |(id, service, titre, corps, jusquau, publie_le)| InfoServiceDto {
                id,
                service,
                titre,
                corps,
                jusquau,
                publie_le,
            },
        )
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    #[test]
    fn la_zone_refuse_une_adresse() {
        assert!(zone_acceptable("Saint-Martin"));
        assert!(zone_acceptable("Quartier des Vignes"));
        for z in [
            "12 rue des Lilas",
            "rue des Lilas",
            "Allée Verte",
            "69001 Lyon",
            "a@b.fr",
            "x",
            "",
        ] {
            assert!(!zone_acceptable(z), "{z}");
        }
    }

    #[test]
    fn dernier_car_compare_la_fin_et_la_marge() {
        let (a, b, c, d) = (
            Uuid::from_u128(1),
            Uuid::from_u128(2),
            Uuid::from_u128(3),
            Uuid::from_u128(4),
        );
        let mut departs = HashMap::new();
        for e in [a, b, c, d] {
            garder_dernier(&mut departs, e, h(16, 0), "Tôt".into());
            garder_dernier(&mut departs, e, h(17, 30), "Tard".into());
        }
        let fins = HashMap::from([
            (a, (h(17, 30), "cours")),
            (b, (h(17, 25), "cours")),
            (c, (h(18, 0), "activite")),
        ]);
        let l = derniers_cars_manques(&departs, &fins);
        // `a` finit à l'heure du départ (marge non tenue), `c` après ; `b` a juste le temps ; `d` n'a rien ce jour.
        assert_eq!(l.iter().map(|x| x.0).collect::<Vec<_>>(), vec![a, c]);
        assert!(l.iter().all(|x| x.1 == h(17, 30) && x.2 == "Tard"));
    }
}
