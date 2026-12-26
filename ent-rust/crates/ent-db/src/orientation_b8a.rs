//! Socle 23, lot B8a « orientation : destinations et campagnes » (`docs/socles/23_BULLETINS.md` §9.1, §9.2, §17.7).
//!
//! * les **destinations** forment le catalogue de l'établissement (BUL-103) ; une destination archivée ne se propose plus ;
//! * une **campagne** de fiches de dialogue vise un niveau d'une année, en mode « famille d'abord » ou « conseil
//!   d'abord » (BUL-300) ; les **étapes** suivent l'ordre du mode et leurs ouvertures ne reculent jamais (BUL-301) ;
//! * la structure ne change qu'en brouillon, les dates d'une étape se décalent tant que la campagne est active
//!   (déclencheurs `orn_structure_garde` et `orn_campagne_garde`, R-B2 par analogie) ;
//! * on **copie** la campagne de l'an passé (BUL-303) : les dates se décalent de l'écart entre les deux années ;
//! * les événements ne portent que des identifiants et des codes.
//!
//! Chaque fonction `*_a` reçoit l'instant. Hors de ce lot : procédures, demandes, gel et clôture (B8b), décisions (B8c).

use crate::finances::publier;
use crate::internat_nuit::{conflit, db, refus};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::orientation::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

pub const NATURES_DESTINATION: [&str; 6] =
    ["niveau", "voie", "serie", "formation", "maintien", "autre"];

/// Les étapes dans l'ordre du mode « famille d'abord » (§9.2).
const ETAPES_FAMILLE: [&str; 7] = [
    "demande_provisoire",
    "avis_provisoire",
    "demande_definitive",
    "proposition",
    "decision",
    "acceptation",
    "appel",
];
/// Mode « conseil d'abord » : la proposition précède la demande définitive.
const ETAPES_CONSEIL: [&str; 7] = [
    "demande_provisoire",
    "avis_provisoire",
    "proposition",
    "demande_definitive",
    "decision",
    "acceptation",
    "appel",
];

fn ordre_du_mode(mode: &str) -> Option<&'static [&'static str; 7]> {
    match mode {
        "famille_dabord" => Some(&ETAPES_FAMILLE),
        "conseil_dabord" => Some(&ETAPES_CONSEIL),
        _ => None,
    }
}

fn texte(v: &str, max: usize, msg: &'static str) -> Result<String, EntDbError> {
    let t = v.trim();
    if t.is_empty() || t.chars().count() > max || t.chars().any(char::is_control) {
        return Err(refus(msg));
    }
    Ok(t.to_string())
}

fn code_valide(v: &str, msg: &'static str) -> Result<String, EntDbError> {
    let t = v.trim();
    let mut c = t.chars();
    let ok = matches!(c.next(), Some(x) if x.is_ascii_lowercase())
        && (2..=40).contains(&t.chars().count())
        && t.chars()
            .all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == '_');
    if !ok {
        return Err(refus(msg));
    }
    Ok(t.to_string())
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn est_23505(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23505"))
}

fn est_23514(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23514"))
}

#[derive(sqlx::FromRow)]
struct LigneDestination {
    id: Uuid,
    code: String,
    libelle: String,
    nature: String,
    interne: bool,
    niveau_cible_id: Option<Uuid>,
    ordre: i16,
    archive_le: Option<DateTime<Utc>>,
}

impl From<LigneDestination> for DestinationDto {
    fn from(l: LigneDestination) -> Self {
        DestinationDto {
            id: l.id,
            code: l.code,
            libelle: l.libelle,
            nature: l.nature,
            interne: l.interne,
            niveau_cible_id: l.niveau_cible_id,
            ordre: l.ordre,
            archivee: l.archive_le.is_some(),
        }
    }
}

const COLONNES_DESTINATION: &str =
    "id, code, libelle, nature, interne, niveau_cible_id, ordre, archive_le";

#[derive(sqlx::FromRow)]
struct LigneCampagne {
    id: Uuid,
    annee_id: Uuid,
    niveau_id: Uuid,
    libelle: String,
    gabarit_code: String,
    mode: String,
    etat: String,
    version: i32,
}

const COLONNES_CAMPAGNE: &str =
    "id, annee_id, niveau_id, libelle, gabarit_code, mode, etat, version";

/// Les étapes saisies, mises dans l'ordre du mode, avec leur rang (1 à 7, celui de l'étape dans l'ordre complet).
/// Refus : mode inconnu, étape inconnue ou en double, fenêtre vide, ouvertures qui reculent, « décision » absente.
fn ordonner_etapes(
    mode: &str,
    etapes: &[EtapeSaisieDto],
) -> Result<Vec<(i16, EtapeSaisieDto)>, EntDbError> {
    let ordre = ordre_du_mode(mode).ok_or_else(|| refus("mode de campagne inconnu"))?;
    if etapes.is_empty() || etapes.len() > 7 {
        return Err(refus("une campagne compte de 1 à 7 étapes"));
    }
    let mut res: Vec<(i16, EtapeSaisieDto)> = Vec::with_capacity(etapes.len());
    for e in etapes {
        let rang = ordre
            .iter()
            .position(|n| *n == e.nature)
            .ok_or_else(|| refus("étape inconnue"))?;
        if res.iter().any(|(r, _)| *r as usize == rang + 1) {
            return Err(refus("une étape ne figure qu'une fois dans la campagne"));
        }
        if e.ferme_le <= e.ouvre_le {
            return Err(refus("une étape se ferme après son ouverture"));
        }
        res.push((rang as i16 + 1, e.clone()));
    }
    res.sort_by_key(|(r, _)| *r);
    if !res.iter().any(|(_, e)| e.nature == "decision") {
        return Err(refus("la campagne comporte l'étape « décision »"));
    }
    if res.windows(2).any(|w| w[1].1.ouvre_le < w[0].1.ouvre_le) {
        return Err(refus("les étapes s'ouvrent dans l'ordre du circuit"));
    }
    Ok(res)
}

/// Les destinations d'une campagne : existantes, vivantes, au plus une par défaut, sans doublon.
async fn verifier_destinations(
    conn: &mut PgConnection,
    etab: Uuid,
    destinations: &[CampagneDestinationDto],
) -> Result<(), EntDbError> {
    if destinations.is_empty() || destinations.len() > 100 {
        return Err(refus("une campagne propose de 1 à 100 destinations"));
    }
    if destinations.iter().filter(|d| d.par_defaut).count() > 1 {
        return Err(refus("une seule destination par défaut"));
    }
    let mut vus: Vec<Uuid> = destinations.iter().map(|d| d.destination_id).collect();
    vus.sort();
    vus.dedup();
    if vus.len() != destinations.len() {
        return Err(refus(
            "une destination ne figure qu'une fois dans la campagne",
        ));
    }
    let vivantes: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM orn_destination WHERE etablissement_id = $1 AND id = ANY($2) AND archive_le IS NULL FOR SHARE",
    )
    .bind(etab)
    .bind(&vus)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    if vivantes.len() != vus.len() {
        return Err(refus("destination inconnue ou archivée"));
    }
    Ok(())
}

async fn charger_campagne(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<LigneCampagne, EntDbError> {
    let sql = format!(
        "SELECT {COLONNES_CAMPAGNE} FROM orn_campagne WHERE etablissement_id = $1 AND id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    );
    sqlx::query_as::<_, LigneCampagne>(&sql)
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

async fn composer(
    conn: &mut PgConnection,
    etab: Uuid,
    l: LigneCampagne,
) -> Result<CampagneDto, EntDbError> {
    let destinations: Vec<(Uuid, bool)> = sqlx::query_as(
        "SELECT cd.destination_id, cd.par_defaut FROM orn_campagne_destination cd \
         JOIN orn_destination d ON d.etablissement_id = cd.etablissement_id AND d.id = cd.destination_id \
         WHERE cd.etablissement_id = $1 AND cd.campagne_id = $2 ORDER BY d.ordre, d.libelle, d.id",
    )
    .bind(etab)
    .bind(l.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let etapes: Vec<(Uuid, String, i16, DateTime<Utc>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT id, nature, ordre, ouvre_le, ferme_le FROM orn_etape \
         WHERE etablissement_id = $1 AND campagne_id = $2 ORDER BY ordre",
    )
    .bind(etab)
    .bind(l.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(CampagneDto {
        id: l.id,
        annee_id: l.annee_id,
        niveau_id: l.niveau_id,
        libelle: l.libelle,
        gabarit_code: l.gabarit_code,
        mode: l.mode,
        etat: l.etat,
        version: l.version,
        destinations: destinations
            .into_iter()
            .map(|(destination_id, par_defaut)| CampagneDestinationDto {
                destination_id,
                par_defaut,
            })
            .collect(),
        etapes: etapes
            .into_iter()
            .map(|(id, nature, ordre, ouvre_le, ferme_le)| EtapeDto {
                id,
                nature,
                ordre,
                ouvre_le,
                ferme_le,
            })
            .collect(),
    })
}

/// L'année et le niveau existent dans l'établissement ; renvoie le début de l'année.
async fn exiger_annee_et_niveau(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
    niveau: Uuid,
) -> Result<NaiveDate, EntDbError> {
    let debut: Option<NaiveDate> = sqlx::query_scalar(
        "SELECT date_debut FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(annee)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let debut = debut.ok_or_else(|| refus("année scolaire inconnue"))?;
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_niveau WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(niveau)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if n == 0 {
        return Err(refus("niveau inconnu"));
    }
    Ok(debut)
}

#[allow(clippy::too_many_arguments)]
async fn inserer_campagne(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    actor: Uuid,
    annee: Uuid,
    niveau: Uuid,
    libelle: &str,
    gabarit: &str,
    mode: &str,
    destinations: &[CampagneDestinationDto],
    etapes: &[(i16, EtapeSaisieDto)],
    maintenant: DateTime<Utc>,
) -> Result<Uuid, EntDbError> {
    let id = Uuid::new_v4();
    let res = sqlx::query(
        "INSERT INTO orn_campagne (id, etablissement_id, annee_id, niveau_id, libelle, gabarit_code, mode, cree_par, cree_le, modifie_le) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$9)",
    )
    .bind(id)
    .bind(etab)
    .bind(annee)
    .bind(niveau)
    .bind(libelle)
    .bind(gabarit)
    .bind(mode)
    .bind(actor)
    .bind(maintenant)
    .execute(&mut **tx)
    .await;
    if let Err(e) = res {
        if est_23505(&e) {
            return Err(conflit(
                "une campagne existe déjà pour cette année et ce niveau",
            ));
        }
        return Err(db(e));
    }
    for d in destinations {
        sqlx::query(
            "INSERT INTO orn_campagne_destination (etablissement_id, campagne_id, destination_id, par_defaut) VALUES ($1,$2,$3,$4)",
        )
        .bind(etab)
        .bind(id)
        .bind(d.destination_id)
        .bind(d.par_defaut)
        .execute(&mut **tx)
        .await
        .map_err(db)?;
    }
    for (rang, e) in etapes {
        sqlx::query(
            "INSERT INTO orn_etape (id, etablissement_id, campagne_id, nature, ordre, ouvre_le, ferme_le, cree_le, modifie_le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(&e.nature)
        .bind(rang)
        .bind(e.ouvre_le)
        .bind(e.ferme_le)
        .bind(maintenant)
        .execute(&mut **tx)
        .await
        .map_err(db)?;
    }
    publier(
        tx,
        etab,
        types::ORIENTATION_CAMPAGNE_CREEE,
        AggregateKind::Orientation,
        id,
        None,
        json!({ "campagne_id": id, "niveau_id": niveau, "annee_id": annee, "mode": mode }),
        Some(actor),
        Causalite::default(),
    )
    .await?;
    Ok(id)
}

impl PgEnt {
    // ───────────────────────── Destinations (BUL-302) ─────────────────────────

    /// Ajoute une destination au catalogue de l'établissement.
    pub async fn creer_destination_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &DestinationSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<DestinationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::OrientationCampagnesGerer)
            .await?;
        let code = code_valide(
            &b.code,
            "code de destination invalide (minuscules, chiffres et _, 2 à 40 signes)",
        )?;
        let libelle = texte(
            &b.libelle,
            120,
            "libellé de destination invalide (1 à 120 caractères)",
        )?;
        if !NATURES_DESTINATION.contains(&b.nature.as_str()) {
            return Err(refus("nature de destination inconnue"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if let Some(n) = b.niveau_cible_id {
            let c: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM ent_niveau WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(n)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if c == 0 {
                return Err(refus("niveau cible inconnu"));
            }
        }
        let id = Uuid::new_v4();
        let res = sqlx::query(
            "INSERT INTO orn_destination (id, etablissement_id, code, libelle, nature, interne, niveau_cible_id, ordre, cree_le, modifie_le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(&code)
        .bind(&libelle)
        .bind(&b.nature)
        .bind(b.interne)
        .bind(b.niveau_cible_id)
        .bind(b.ordre)
        .bind(maintenant)
        .execute(&mut *tx)
        .await;
        if let Err(e) = res {
            if est_23505(&e) {
                return Err(conflit("ce code de destination existe déjà"));
            }
            return Err(db(e));
        }
        publier(
            &mut tx,
            etab,
            types::ORIENTATION_DESTINATIONS_MAJ,
            AggregateKind::Orientation,
            id,
            None,
            json!({ "destination_id": id, "geste": "creee" }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(DestinationDto {
            id,
            code,
            libelle,
            nature: b.nature.clone(),
            interne: b.interne,
            niveau_cible_id: b.niveau_cible_id,
            ordre: b.ordre,
            archivee: false,
        })
    }

    /// Renomme, reclasse, archive ou rétablit une destination. Une destination archivée reste lisible dans les
    /// campagnes qui l'utilisent déjà ; on ne la propose plus dans une nouvelle campagne.
    pub async fn modifier_destination_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &DestinationMajDto,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::OrientationCampagnesGerer)
            .await?;
        let libelle = texte(
            &b.libelle,
            120,
            "libellé de destination invalide (1 à 120 caractères)",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE orn_destination SET libelle = $3, ordre = COALESCE($4::smallint, ordre), modifie_le = $5, \
                 archive_le = CASE WHEN $6::boolean IS NULL THEN archive_le \
                                   WHEN $6 THEN COALESCE(archive_le, $5) ELSE NULL END \
             WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&libelle)
        .bind(b.ordre)
        .bind(maintenant)
        .bind(b.archivee)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        publier(
            &mut tx,
            etab,
            types::ORIENTATION_DESTINATIONS_MAJ,
            AggregateKind::Orientation,
            id,
            None,
            json!({ "destination_id": id, "geste": match b.archivee { Some(true) => "archivee", Some(false) => "retablie", None => "modifiee" } }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Le catalogue, dans l'ordre choisi. Les archivées ne viennent qu'à la demande.
    pub async fn lister_destinations_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        avec_archivees: bool,
    ) -> Result<Vec<DestinationDto>, EntDbError> {
        self.exiger_suivi_orientation(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = format!(
            "SELECT {COLONNES_DESTINATION} FROM orn_destination WHERE etablissement_id = $1 \
             AND ($2 OR archive_le IS NULL) ORDER BY ordre, libelle, id"
        );
        let l: Vec<LigneDestination> = sqlx::query_as(&sql)
            .bind(etab)
            .bind(avec_archivees)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(Into::into).collect())
    }

    /// Lire une campagne : gérer ou suivre suffit.
    async fn exiger_suivi_orientation(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::OrientationSuivre)
            .await
            .is_ok()
        {
            return Ok(());
        }
        self.fin_exiger(etab, actor, role, Action::OrientationCampagnesGerer)
            .await
    }

    // ───────────────────────── Campagnes (BUL-300, BUL-301, BUL-303) ─────────────────────────

    /// Crée une campagne en brouillon, avec ses destinations proposées et ses étapes.
    pub async fn creer_campagne_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CampagneSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<CampagneDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::OrientationCampagnesGerer)
            .await?;
        let libelle = texte(
            &b.libelle,
            120,
            "libellé de campagne invalide (1 à 120 caractères)",
        )?;
        let gabarit = code_valide(
            &b.gabarit_code,
            "code de gabarit invalide (minuscules, chiffres et _, 2 à 40 signes)",
        )?;
        let etapes = ordonner_etapes(&b.mode, &b.etapes)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_annee_et_niveau(&mut tx, etab, b.annee_id, b.niveau_id).await?;
        verifier_destinations(&mut tx, etab, &b.destinations).await?;
        let id = inserer_campagne(
            &mut tx,
            etab,
            actor,
            b.annee_id,
            b.niveau_id,
            &libelle,
            &gabarit,
            &b.mode,
            &b.destinations,
            &etapes,
            maintenant,
        )
        .await?;
        let l = charger_campagne(&mut tx, etab, id, false).await?;
        let dto = composer(&mut tx, etab, l).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Copie une campagne vers une autre année : même niveau, mode, gabarit, destinations vivantes et étapes décalées.
    pub async fn copier_campagne_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        source: Uuid,
        b: &CampagneCopieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<CampagneDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::OrientationCampagnesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = charger_campagne(&mut tx, etab, source, false).await?;
        if s.annee_id == b.annee_cible_id {
            return Err(refus("la copie vise une autre année que la source"));
        }
        let debut_source: NaiveDate = sqlx::query_scalar(
            "SELECT date_debut FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(s.annee_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let debut_cible =
            exiger_annee_et_niveau(&mut tx, etab, b.annee_cible_id, s.niveau_id).await?;
        let decalage = Duration::days((debut_cible - debut_source).num_days());
        let src = composer(&mut tx, etab, s).await?;
        // Les destinations archivées depuis ne suivent pas ; si plus rien ne reste, la copie est refusée.
        let vivantes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM orn_destination WHERE etablissement_id = $1 AND id = ANY($2) AND archive_le IS NULL",
        )
        .bind(etab)
        .bind(src.destinations.iter().map(|d| d.destination_id).collect::<Vec<_>>())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let destinations: Vec<CampagneDestinationDto> = src
            .destinations
            .iter()
            .filter(|d| vivantes.contains(&d.destination_id))
            .cloned()
            .collect();
        verifier_destinations(&mut tx, etab, &destinations).await?;
        let etapes: Vec<(i16, EtapeSaisieDto)> = src
            .etapes
            .iter()
            .map(|e| {
                (
                    e.ordre,
                    EtapeSaisieDto {
                        nature: e.nature.clone(),
                        ouvre_le: e.ouvre_le + decalage,
                        ferme_le: e.ferme_le + decalage,
                    },
                )
            })
            .collect();
        let libelle = match &b.libelle {
            Some(l) => texte(l, 120, "libellé de campagne invalide (1 à 120 caractères)")?,
            None => src.libelle.clone(),
        };
        let id = inserer_campagne(
            &mut tx,
            etab,
            actor,
            b.annee_cible_id,
            src.niveau_id,
            &libelle,
            &src.gabarit_code,
            &src.mode,
            &destinations,
            &etapes,
            maintenant,
        )
        .await?;
        let l = charger_campagne(&mut tx, etab, id, false).await?;
        let dto = composer(&mut tx, etab, l).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Décale les dates d'une étape (brouillon ou campagne active), sans jamais faire reculer l'ordre du circuit.
    pub async fn ajuster_etape_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        campagne: Uuid,
        b: &EtapeSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<CampagneDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::OrientationCampagnesGerer)
            .await?;
        if b.ferme_le <= b.ouvre_le {
            return Err(refus("une étape se ferme après son ouverture"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = charger_campagne(&mut tx, etab, campagne, true).await?;
        if !matches!(c.etat.as_str(), "brouillon" | "active") {
            return Err(conflit(
                "les dates ne se décalent qu'en brouillon ou en campagne active",
            ));
        }
        let mut dto = composer(&mut tx, etab, c).await?;
        let cible = dto
            .etapes
            .iter_mut()
            .find(|e| e.nature == b.nature)
            .ok_or_else(|| refus("cette étape ne fait pas partie de la campagne"))?;
        cible.ouvre_le = b.ouvre_le;
        cible.ferme_le = b.ferme_le;
        if dto.etapes.windows(2).any(|w| w[1].ouvre_le < w[0].ouvre_le) {
            return Err(refus("les étapes s'ouvrent dans l'ordre du circuit"));
        }
        let res = sqlx::query(
            "UPDATE orn_etape SET ouvre_le = $4, ferme_le = $5, modifie_le = $6 \
             WHERE etablissement_id = $1 AND campagne_id = $2 AND nature = $3",
        )
        .bind(etab)
        .bind(campagne)
        .bind(&b.nature)
        .bind(b.ouvre_le)
        .bind(b.ferme_le)
        .bind(maintenant)
        .execute(&mut *tx)
        .await;
        if let Err(e) = res {
            if est_23514(&e) {
                return Err(conflit("les dates de cette étape ne se modifient plus"));
            }
            return Err(db(e));
        }
        sqlx::query("UPDATE orn_campagne SET version = version + 1, modifie_le = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(campagne)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        publier(
            &mut tx,
            etab,
            types::ORIENTATION_ETAPE_AJUSTEE,
            AggregateKind::Orientation,
            campagne,
            None,
            json!({ "campagne_id": campagne, "etape": b.nature }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        dto.version += 1;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Active une campagne (brouillon → active) : à partir de là, sa structure est figée.
    pub async fn activer_campagne_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        campagne: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<CampagneDto, EntDbError> {
        self.changer_etat_campagne(
            etab,
            actor,
            role,
            campagne,
            "brouillon",
            "active",
            types::ORIENTATION_CAMPAGNE_ACTIVEE,
            maintenant,
        )
        .await
    }

    /// Abandonne une campagne encore en brouillon (brouillon → archivée) ; elle reste lisible.
    pub async fn abandonner_campagne_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        campagne: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<CampagneDto, EntDbError> {
        self.changer_etat_campagne(
            etab,
            actor,
            role,
            campagne,
            "brouillon",
            "archivee",
            types::ORIENTATION_CAMPAGNE_ARCHIVEE,
            maintenant,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn changer_etat_campagne(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        campagne: Uuid,
        de: &str,
        vers: &str,
        evenement: &'static str,
        maintenant: DateTime<Utc>,
    ) -> Result<CampagneDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::OrientationCampagnesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = charger_campagne(&mut tx, etab, campagne, true).await?;
        if c.etat != de {
            return Err(conflit(
                "la campagne n'est pas dans l'état attendu pour ce geste",
            ));
        }
        if vers == "active" {
            let (a_destination, a_decision, destinations_vivantes): (bool, bool, bool) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM orn_campagne_destination WHERE etablissement_id = $1 AND campagne_id = $2), \
                        EXISTS (SELECT 1 FROM orn_etape WHERE etablissement_id = $1 AND campagne_id = $2 AND nature = 'decision'), \
                        NOT EXISTS (SELECT 1 FROM orn_campagne_destination cd \
                                    JOIN orn_destination d ON d.etablissement_id = cd.etablissement_id AND d.id = cd.destination_id \
                                    WHERE cd.etablissement_id = $1 AND cd.campagne_id = $2 AND d.archive_le IS NOT NULL)",
            )
            .bind(etab)
            .bind(campagne)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !a_destination || !a_decision {
                return Err(refus(
                    "une campagne s'active avec au moins une destination et l'étape « décision »",
                ));
            }
            if !destinations_vivantes {
                return Err(conflit("une destination de la campagne a été archivée depuis : la retirer ou la rétablir"));
            }
        }
        sqlx::query("UPDATE orn_campagne SET etat = $3, version = version + 1, modifie_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(campagne)
            .bind(vers)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        publier(
            &mut tx,
            etab,
            evenement,
            AggregateKind::Orientation,
            campagne,
            None,
            json!({ "campagne_id": campagne, "de": de, "vers": vers }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        let l = charger_campagne(&mut tx, etab, campagne, false).await?;
        let dto = composer(&mut tx, etab, l).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Une campagne avec ses destinations et ses étapes.
    pub async fn voir_campagne_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        campagne: Uuid,
    ) -> Result<CampagneDto, EntDbError> {
        self.exiger_suivi_orientation(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = charger_campagne(&mut tx, etab, campagne, false).await?;
        let dto = composer(&mut tx, etab, l).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Les campagnes d'une année (ou de toutes), les plus récentes d'abord, sans leurs étapes.
    pub async fn lister_campagnes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: Option<Uuid>,
    ) -> Result<Vec<CampagneDto>, EntDbError> {
        self.exiger_suivi_orientation(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = format!(
            "SELECT {COLONNES_CAMPAGNE} FROM orn_campagne WHERE etablissement_id = $1 AND ($2::uuid IS NULL OR annee_id = $2) \
             ORDER BY cree_le DESC, id"
        );
        let l: Vec<LigneCampagne> = sqlx::query_as(&sql)
            .bind(etab)
            .bind(annee)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut res = Vec::with_capacity(l.len());
        for c in l {
            res.push(composer(&mut tx, etab, c).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(res)
    }
}
