//! Socle 49 (paie), lot RH3b (`docs/socles/49_PAIE.md` §25 ; RHP-145 à 150, RHP-154 ; R-RH14, R-RH22) : règles d'acquisition
//! paramétrées et acquisition mensuelle idempotente, décompte des congés validés au socle 15, heures du salarié (demande,
//! validation), régularisation de fin de période d'annualisation proposée puis décidée.
//!
//! * **aucune valeur réglementaire dans le code** : quantité mensuelle, plafond, assimilation des absences viennent de la
//!   règle, datée et sourcée [NV] ; une règle ne se chevauche pas ;
//! * **idempotence** (R-RH14) : un mouvement d'acquisition par (salarié, type, mois), un décompte par (type, absence) ;
//!   c'est l'index unique de la base qui l'impose, pas un test applicatif ;
//! * la demande de congé **vit au socle 15** : ce lot ne fait que décrémenter le compteur d'une absence validée, et recréditer
//!   si elle est annulée ;
//! * heures : demandées (`rh.temps.gerer`), validées ou refusées (`rh.temps.valider`), **jamais par le salarié lui-même** ;
//! * régularisation d'annualisation : **proposée** par le calcul, jamais appliquée seule ; décision motivée de la gestion.
//!
//! * **décompte des congés payés** (compteur `cp`, réglage proposé du 22 décembre 2026) : en jours ouvrables (défaut) ou
//!   ouvrés selon l'employeur ; fériés chômés non décomptés ; le même mode vaut pour l'acquisition, le décompte, le solde et
//!   l'indemnité (RH13b) ;
//!
//! Hors de ce lot : indemnité de congés payés et provision (RH13b), contrôles de contingent (RH4b), écrans (RH-W3).

use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::service::{EntDbError, PgEnt};
use crate::structure_feries::{est_alsace_moselle, feries, Territoire};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use domain_eleve::paie_rh::{
    acquisition_mois, conge_millis, conges_pris_milli, convertir_conges, ecart_annualisation,
    CONGES_OUVRABLES, CONGES_OUVRES,
};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::paie_rh::*;
use uuid::Uuid;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn premier_du_mois(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap_or(d)
}

fn texte_ok(t: &str, min: usize, max: usize) -> bool {
    let n = t.trim().chars().count();
    n >= min && n <= max && !t.chars().any(char::is_control)
}

/// Le jour d'un instant dans le fuseau de l'établissement (`ent_etablissement_parametre.fuseau`, défaut Europe/Paris) :
/// jamais la date UTC, qui diffère entre minuit et une ou deux heures à Paris.
pub(crate) async fn jour_etab(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    instant: DateTime<Utc>,
) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT ent_aujourdhui_etab($1, $2)")
        .bind(etab)
        .bind(instant)
        .fetch_one(conn)
        .await
        .map_err(db)
}

/// Le salarié est-il l'acteur (R-RH22 : personne ne décide sur sa propre paie) ? Au sens de l'**individu** : un second
/// compte ou une fiche reliée ne fait pas une autre personne. Pour **refuser** seulement.
pub(crate) async fn est_soi_meme(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    salarie: Uuid,
    actor: Uuid,
) -> Result<bool, EntDbError> {
    let agent: Option<Uuid> = sqlx::query_scalar(
        "SELECT agent_id FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(salarie)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    match agent {
        Some(a) => crate::individu::compte_est_agent(conn, etab, actor, a).await,
        None => Ok(false),
    }
}

/// Le salarié est-il la fiche de **ce compte** ? Pour **accorder** (« ma propre fiche ») : l'individu n'accorde rien.
pub(crate) async fn est_ma_fiche(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    salarie: Uuid,
    actor: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_rh_salarie s \
           JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
          WHERE s.etablissement_id = $1 AND s.id = $2 AND p.user_id = $3)",
    )
    .bind(etab)
    .bind(salarie)
    .bind(actor)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Mode de décompte des congés payés de l'employeur du salarié : (employeur, mode en vigueur).
pub(crate) async fn mode_conges(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    salarie: Uuid,
) -> Result<(Uuid, String), EntDbError> {
    sqlx::query_as(
        "SELECT e.id, e.conges_mode FROM ent_rh_salarie s \
           JOIN ent_rh_employeur e ON e.etablissement_id = s.etablissement_id AND e.id = s.employeur_id \
          WHERE s.etablissement_id = $1 AND s.id = $2",
    )
    .bind(etab)
    .bind(salarie)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Fériés du territoire de l'établissement pour les années données : (date, code).
async fn feries_etab(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    annees: std::ops::RangeInclusive<i32>,
) -> Result<Vec<(NaiveDate, &'static str)>, EntDbError> {
    let profil: Option<(Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT departement_code, regime_local FROM ent_etablissement_profil WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    let (dep, regime) = profil.unwrap_or((None, None));
    let territoire = Territoire::depuis_departement(dep.as_deref());
    let am = est_alsace_moselle(regime.as_deref(), dep.as_deref());
    Ok(annees
        .flat_map(|a| feries(a, territoire, am))
        .map(|f| (f.date, f.code))
        .collect())
}

/// Codes des fériés travaillés chez un employeur.
pub(crate) async fn feries_travailles(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    employeur: Uuid,
) -> Result<Vec<String>, EntDbError> {
    sqlx::query_scalar(
        "SELECT code FROM ent_rh_ferie_travaille \
          WHERE etablissement_id = $1 AND employeur_id = $2 AND retire_le IS NULL ORDER BY code",
    )
    .bind(etab)
    .bind(employeur)
    .fetch_all(conn)
    .await
    .map_err(db)
}

type LigneHeure = (Uuid, Uuid, NaiveDate, String, i32, String, bool);

/// Jours chômés de `du` à un mois après `au` : fériés légaux du territoire et fériés posés au calendrier, sans ceux que
/// l'employeur fait travailler.
async fn jours_chomes(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    employeur: Uuid,
    du: NaiveDate,
    au: NaiveDate,
) -> Result<std::collections::BTreeSet<NaiveDate>, EntDbError> {
    let travailles = feries_travailles(&mut *conn, etab, employeur).await?;
    let legaux = feries_etab(&mut *conn, etab, du.year()..=au.year() + 1).await?;
    let travaille = |c: &str| travailles.iter().any(|t| t == c);
    let calendrier: Vec<NaiveDate> = sqlx::query_scalar(
        "SELECT jour FROM ent_jour_calendrier WHERE etablissement_id = $1 AND kind = 'ferie' \
            AND jour BETWEEN $2 AND $3::date + 31",
    )
    .bind(etab)
    .bind(du)
    .bind(au)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut chomes: std::collections::BTreeSet<NaiveDate> = legaux
        .iter()
        .filter(|(_, c)| !travaille(c))
        .map(|(d, _)| *d)
        .collect();
    // Un férié légal travaillé le reste, même s'il figure aussi au calendrier.
    chomes.extend(
        calendrier
            .into_iter()
            .filter(|j| !legaux.iter().any(|(d, c)| d == j && travaille(c))),
    );
    Ok(chomes)
}

type Intervalle = (NaiveDateTime, NaiveDateTime);

/// Congés payés à décompter pour les intervalles d'une absence (heure locale), dans le mode de l'employeur. Les plages qui
/// se suivent sans demi-journée travaillée entre elles forment un bloc ; chaque bloc
/// se compte selon `conges_pris_milli`, les demi-journées en moins aux extrémités.
fn decompte_cp(
    intervalles: &[Intervalle],
    mode: &str,
    chomes: &std::collections::BTreeSet<NaiveDate>,
) -> i64 {
    let dernier = |i: &Intervalle| (i.1 - chrono::Duration::hours(3)).date().max(i.0.date());
    let mut blocs: Vec<Vec<Intervalle>> = Vec::new();
    // Le jour même, ou le lendemain sans demi-journée travaillée entre les deux (fin l'après-midi, reprise le matin).
    let suit = |b: &[Intervalle], i: &Intervalle| {
        b.iter()
            .map(|x| (dernier(x), x.1))
            .max()
            .is_some_and(|(jour, fin)| {
                let soir = fin.date() > jour
                    || fin.time() > NaiveTime::from_hms_opt(13, 0, 0).unwrap_or_default();
                let matin = i.0.time() < NaiveTime::from_hms_opt(12, 0, 0).unwrap_or_default();
                i.0.date() <= jour
                    || (i.0.date() == jour + chrono::Duration::days(1) && soir && matin)
            })
    };
    for i in intervalles {
        match blocs.last_mut() {
            Some(b) if suit(b, i) => b.push(*i),
            _ => blocs.push(vec![*i]),
        }
    }
    blocs
        .iter()
        .map(|b| {
            let du = b[0].0.date();
            let au = b.iter().map(dernier).max().unwrap_or(du);
            let presents = conge_millis(b, chomes);
            if du == au && presents == 500 {
                return 500;
            }
            // Une absence qui s'achève en matinée : reprise le jour même, rien n'est compté après.
            let fin = b.iter().map(|x| x.1).max().unwrap_or(b[0].1);
            let matinee = fin.date() == au
                && fin.time() > NaiveTime::from_hms_opt(3, 0, 0).unwrap_or_default()
                && fin.time() <= NaiveTime::from_hms_opt(13, 0, 0).unwrap_or_default();
            let q = conges_pris_milli(du, au, mode, matinee, &|j| chomes.contains(&j));
            // Demi-journées aux extrémités : départ à midi ou après, retour avant 13 h.
            let apres_midi = b[0].0.time() >= NaiveTime::from_hms_opt(12, 0, 0).unwrap_or_default();
            (q - i64::from(apres_midi) * 500 - i64::from(matinee) * 500).max(0)
        })
        .sum()
}

fn heure_dto(l: LigneHeure) -> HeureDto {
    HeureDto {
        id: l.0,
        salarie_id: l.1,
        le: l.2,
        nature: l.3,
        duree_centi: l.4,
        etat: l.5,
        attestee: l.6,
    }
}

type LigneRegul = (Uuid, Uuid, Uuid, i64, i64, i64, String);

fn regul_dto(l: LigneRegul) -> RegularisationDto {
    RegularisationDto {
        id: l.0,
        salarie_id: l.1,
        regime_id: l.2,
        heures_annuelles_milli: l.3,
        heures_faites_milli: l.4,
        ecart_milli: l.5,
        etat: l.6,
    }
}

const COLS_HEURE: &str = "id, salarie_id, le, nature, duree_centi, etat, attestee";
const COLS_REGUL: &str =
    "id, salarie_id, regime_id, heures_annuelles_milli, heures_faites_milli, ecart_milli, etat";

impl PgEnt {
    /// Définit la règle d'acquisition d'un compteur (`rh.temps.gerer`) ; le chevauchement de deux règles est refusé.
    pub async fn rh_definir_regle_acquisition_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        code: &str,
        s: &DefinirRegleAcquisitionBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RegleAcquisitionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhTempsGerer)
            .await?;
        if s.au.is_some_and(|a| a < s.du) {
            return Err(refus("la fin précède le début de la règle"));
        }
        if !(1..=100_000_000).contains(&s.quantite_mensuelle_milli) {
            return Err(refus("quantité mensuelle hors limites"));
        }
        if s.plafond_milli
            .is_some_and(|p| !(1..=1_000_000_000).contains(&p) || p < s.quantite_mensuelle_milli)
        {
            return Err(refus(
                "plafond hors limites ou inférieur à l'acquisition d'un mois",
            ));
        }
        if !texte_ok(&s.source_texte, 3, 300) {
            return Err(refus(
                "la source de la règle est obligatoire (3 à 300 caractères)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let type_id: Uuid = sqlx::query_scalar(
            "SELECT id FROM ent_rh_compteur_type WHERE etablissement_id = $1 AND code = $2",
        )
        .bind(etab)
        .bind(code)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| refus("ce type de compteur n'est pas déclaré"))?;
        let conges_mode = match s.conges_mode.as_deref() {
            Some(m @ (CONGES_OUVRABLES | CONGES_OUVRES)) => m.to_string(),
            Some(_) => return Err(refus("mode de décompte : ouvrables ou ouvres")),
            None => {
                let tous_ouvres: bool = sqlx::query_scalar(
                    "SELECT COALESCE(bool_and(conges_mode = 'ouvres'), false) FROM ent_rh_employeur \
                      WHERE etablissement_id = $1",
                )
                .bind(etab)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if tous_ouvres {
                    CONGES_OUVRES.to_string()
                } else {
                    CONGES_OUVRABLES.to_string()
                }
            }
        };
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_regle_acquisition (id, etablissement_id, type_id, du, au, quantite_mensuelle_milli, \
                    plafond_milli, assimile_absences, source_texte, decide_par_user_id, decide_le, conges_mode) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, btrim($9), $10, $11, $12)",
        )
        .bind(id)
        .bind(etab)
        .bind(type_id)
        .bind(s.du)
        .bind(s.au)
        .bind(s.quantite_mensuelle_milli)
        .bind(s.plafond_milli)
        .bind(s.assimile_absences)
        .bind(&s.source_texte)
        .bind(actor)
        .bind(maintenant)
        .bind(&conges_mode)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23P01") => {
                conflit("une règle couvre déjà cette période pour ce compteur")
            }
            e => db(e),
        })?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "regle_acquisition_definie",
            None,
            Some(id),
            Some(code),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(RegleAcquisitionDto {
            id,
            code: code.to_string(),
            du: s.du,
            au: s.au,
            quantite_mensuelle_milli: s.quantite_mensuelle_milli,
            plafond_milli: s.plafond_milli,
            assimile_absences: s.assimile_absences,
            source_texte: s.source_texte.trim().to_string(),
            conges_mode,
        })
    }

    /// Règles d'acquisition de l'établissement (`rh.temps.gerer` ou `rh.dossier.lire`).
    pub async fn rh_regles_acquisition_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<RegleAcquisitionDto>, EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::RhTempsGerer)
            .await
            .is_err()
        {
            self.fin_exiger(etab, actor, role, Action::RhDossierLire)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(
            Uuid,
            String,
            NaiveDate,
            Option<NaiveDate>,
            i64,
            Option<i64>,
            bool,
            String,
            String,
        )> = sqlx::query_as(
            "SELECT r.id, t.code, r.du, r.au, r.quantite_mensuelle_milli, r.plafond_milli, r.assimile_absences, r.source_texte, \
                    r.conges_mode \
               FROM ent_rh_regle_acquisition r \
               JOIN ent_rh_compteur_type t ON t.etablissement_id = r.etablissement_id AND t.id = r.type_id \
              WHERE r.etablissement_id = $1 ORDER BY t.code, r.du",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|r| RegleAcquisitionDto {
                id: r.0,
                code: r.1,
                du: r.2,
                au: r.3,
                quantite_mensuelle_milli: r.4,
                plafond_milli: r.5,
                assimile_absences: r.6,
                source_texte: r.7,
                conges_mode: r.8,
            })
            .collect())
    }

    /// Acquisition du mois pour tous les salariés sous contrat (`rh.temps.gerer`) : tâche mensuelle, **rejouable sans effet**.
    /// Le mois est un jour quelconque du mois visé ; un mois futur est refusé.
    pub async fn rh_acquerir_mois_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        mois: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<AcquisitionMoisDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhTempsGerer)
            .await?;
        self.rh_acquerir_mois_interne(etab, Some(actor), mois, maintenant)
            .await
    }

    /// Acquisition d'un mois sans contrôle de droit : `actor` absent (tâche planifiée), les mouvements portent le compte qui
    /// a décidé la règle appliquée.
    pub(crate) async fn rh_acquerir_mois_interne(
        &self,
        etab: Uuid,
        actor: Option<Uuid>,
        mois: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<AcquisitionMoisDto, EntDbError> {
        let debut = premier_du_mois(mois);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if debut > jour_etab(&mut tx, etab, maintenant).await? {
            return Err(refus("l'acquisition d'un mois futur est refusée"));
        }
        // Règles en vigueur le premier du mois (une règle qui commence en cours de mois s'applique au mois suivant).
        let regles: Vec<(Uuid, i64, Option<i64>, String, String, Uuid)> = sqlx::query_as(
            "SELECT r.type_id, r.quantite_mensuelle_milli, r.plafond_milli, t.code, r.conges_mode, r.decide_par_user_id \
               FROM ent_rh_regle_acquisition r \
               JOIN ent_rh_compteur_type t ON t.etablissement_id = r.etablissement_id AND t.id = r.type_id \
              WHERE r.etablissement_id = $1 AND r.du <= $2 AND (r.au IS NULL OR r.au >= $2) ORDER BY r.type_id",
        )
        .bind(etab)
        .bind(debut)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let fin = (debut + chrono::Months::new(1)).pred_opt().unwrap_or(debut);
        let jours_du_mois = fin.day();
        // Jours calendaires couverts par un contrat, par salarié (verrou de la ligne du salarié).
        let salaries: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT s.id, COALESCE(sum(GREATEST(0, LEAST($3::date, COALESCE(k.fin_le, k.au, $3::date)) \
                        - GREATEST($2::date, k.du) + 1)), 0)::BIGINT \
               FROM ent_rh_salarie s \
               JOIN ent_rh_contrat k ON k.etablissement_id = s.etablissement_id AND k.salarie_id = s.id \
                AND k.etat IN ('signe', 'en_cours', 'rompu', 'termine') \
              WHERE s.etablissement_id = $1 \
              GROUP BY s.id HAVING COALESCE(sum(GREATEST(0, LEAST($3::date, COALESCE(k.fin_le, k.au, $3::date)) \
                        - GREATEST($2::date, k.du) + 1)), 0) > 0 \
              ORDER BY s.id",
        )
        .bind(etab)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let (mut creees, mut deja, mut sans_effet) = (0u32, 0u32, 0u32);
        for (salarie, jours) in salaries {
            sqlx::query("SELECT true FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab)
                .bind(salarie)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            // Lu après le verrou du salarié : un changement de mode concurrent est déjà visible.
            let (_, mode) = mode_conges(&mut tx, etab, salarie).await?;
            for (type_id, mensuel, plafond, code, mode_regle, decideur) in &regles {
                let dans_le_mode = |v: i64| {
                    if code == "cp" {
                        convertir_conges(v, mode_regle, &mode)
                    } else {
                        v
                    }
                };
                let deja_fait: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM ent_rh_compteur_mvt WHERE etablissement_id = $1 AND type_id = $2 \
                        AND origine = 'acquisition' AND source_id = md5($3::uuid::text || $2::uuid::text || $4::date::text)::uuid) \
                     OR EXISTS (SELECT 1 FROM ent_rh_acquisition_faite WHERE etablissement_id = $1 AND type_id = $2 \
                        AND salarie_id = $3 AND mois = $4) \
                     OR EXISTS (SELECT 1 FROM ent_rh_compteur_mvt WHERE etablissement_id = $1 AND type_id = $2 \
                        AND salarie_id = $3 AND origine = 'reprise' AND date_mvt > $4)",
                )
                .bind(etab)
                .bind(type_id)
                .bind(salarie)
                .bind(debut)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if deja_fait {
                    deja += 1;
                    continue;
                }
                let courant: i64 = sqlx::query_scalar(
                    "SELECT COALESCE(sum(quantite_milli), 0)::BIGINT FROM ent_rh_compteur_mvt \
                      WHERE etablissement_id = $1 AND salarie_id = $2 AND type_id = $3",
                )
                .bind(etab)
                .bind(salarie)
                .bind(type_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                let q = acquisition_mois(
                    dans_le_mode(*mensuel),
                    u32::try_from(jours).unwrap_or(0),
                    jours_du_mois,
                    courant,
                    plafond.map(dans_le_mode),
                );
                sqlx::query(
                    "INSERT INTO ent_rh_acquisition_faite (id, etablissement_id, salarie_id, type_id, mois, traite_le) \
                     VALUES ($1, $2, $3, $4, $5, $6)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(salarie)
                .bind(type_id)
                .bind(debut)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                if q == 0 {
                    sans_effet += 1;
                    continue;
                }
                sqlx::query(
                    "INSERT INTO ent_rh_compteur_mvt (id, etablissement_id, salarie_id, type_id, date_mvt, quantite_milli, \
                            origine, source_id, par_user_id, cree_le) \
                     VALUES ($1, $2, $3, $4, $5, $6, 'acquisition', md5($3::uuid::text || $4::uuid::text || $5::date::text)::uuid, $7, $8)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(salarie)
                .bind(type_id)
                .bind(debut)
                .bind(q)
                .bind(actor.unwrap_or(*decideur))
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                creees += 1;
            }
        }
        // La tâche planifiée ne journalise que ce qu'elle a réellement crédité.
        let auteur = actor.or_else(|| (creees > 0).then(|| regles.first().map(|r| r.5)).flatten());
        if let Some(auteur) = auteur {
            journaliser_detail(
                &mut tx,
                etab,
                auteur,
                "acquisition_mensuelle",
                None,
                None,
                Some(&debut.format("%Y-%m").to_string()),
                maintenant,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(AcquisitionMoisDto {
            mois: debut,
            creees,
            deja_faites: deja,
            sans_effet,
        })
    }

    /// Décompte d'un congé validé au socle 15 (`rh.temps.gerer`) : un mouvement de prise par absence, jamais deux.
    /// Rend le nouveau solde. Une absence non validée, ou d'un autre salarié, est refusée.
    pub async fn rh_decompter_conge_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        code: &str,
        absence: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<SoldeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhTempsGerer)
            .await?;
        self.rh_decompter_interne(etab, actor, true, salarie, code, absence, maintenant)
            .await
    }

    /// Décompte sans contrôle de droit. `geste` vrai : un compte agit (jamais sur ses propres compteurs) ; faux : tâche
    /// planifiée, `actor` n'est que le compte porté par le mouvement.
    pub(crate) async fn rh_decompter_interne(
        &self,
        etab: Uuid,
        actor: Uuid,
        geste: bool,
        salarie: Uuid,
        code: &str,
        absence: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<SoldeDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_scalar::<_, bool>(
            "SELECT true FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        // Personne n'agit sur son propre temps de travail ni sur ses compteurs (R-RH41).
        if geste && est_soi_meme(&mut tx, etab, salarie, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        // Dates à l'heure de l'établissement. La fin reculée de trois heures tombe sur le dernier jour d'absence.
        let (debut, _fin, etat): (NaiveDateTime, NaiveDateTime, String) = sqlx::query_as(
            "SELECT a.debut AT TIME ZONE z.fuseau, a.fin AT TIME ZONE z.fuseau, a.etat FROM ent_absp_absence a \
               CROSS JOIN LATERAL (SELECT COALESCE((SELECT p.fuseau FROM ent_etablissement_parametre p \
                    WHERE p.etablissement_id = a.etablissement_id), 'Europe/Paris') AS fuseau) z \
               JOIN ent_rh_salarie s ON s.etablissement_id = a.etablissement_id AND s.agent_id = a.agent_id \
              WHERE a.etablissement_id = $1 AND a.id = $2 AND s.id = $3",
        )
        .bind(etab)
        .bind(absence)
        .bind(salarie)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if !["validee", "prise_en_compte", "traitee", "close", "passee"].contains(&etat.as_str()) {
            return Err(conflit("seule une absence validée se décompte"));
        }
        // Absence discontinue : seules ses plages comptent. Heures locales de l'établissement, pour les demi-journées.
        let intervalles: Vec<(chrono::NaiveDateTime, chrono::NaiveDateTime)> = sqlx::query_as(
            "WITH f AS (SELECT COALESCE((SELECT p.fuseau FROM ent_etablissement_parametre p WHERE p.etablissement_id = $1), \
                               'Europe/Paris') AS z) \
             SELECT x.debut AT TIME ZONE f.z, x.fin AT TIME ZONE f.z FROM f, ( \
                 SELECT debut, fin FROM ent_absp_plage WHERE etablissement_id = $1 AND absence_id = $2 AND retiree_le IS NULL \
                 UNION ALL \
                 SELECT debut, fin FROM ent_absp_absence a WHERE a.etablissement_id = $1 AND a.id = $2 \
                    AND NOT EXISTS (SELECT 1 FROM ent_absp_plage WHERE etablissement_id = $1 AND absence_id = $2 AND retiree_le IS NULL) \
             ) x ORDER BY 1",
        )
        .bind(etab)
        .bind(absence)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // L'intervalle est [début, fin[ : la fin reculée de trois heures tombe sur le dernier jour d'absence.
        let du = intervalles.first().map_or(debut.date(), |i| i.0.date());
        let au = intervalles
            .iter()
            .map(|i| (i.1 - chrono::Duration::hours(3)).date())
            .max()
            .unwrap_or(du)
            .max(du);
        let (type_id, libelle, unite): (Uuid, String, String) = sqlx::query_as(
            "SELECT id, libelle, unite FROM ent_rh_compteur_type WHERE etablissement_id = $1 AND code = $2",
        )
        .bind(etab)
        .bind(code)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| refus("ce type de compteur n'est pas déclaré"))?;
        if unite != "jours" {
            return Err(refus("un congé se décompte sur un compteur en jours"));
        }
        // Un jour férié chômé n'est pas un jour de congé.
        let (employeur, mode) = mode_conges(&mut tx, etab, salarie).await?;
        let chomes = jours_chomes(&mut tx, etab, employeur, du, au).await?;
        let quantite = if code == "cp" {
            decompte_cp(&intervalles, &mode, &chomes)
        } else {
            conge_millis(&intervalles, &chomes)
        };
        if quantite == 0 {
            return Err(refus("aucun jour à décompter"));
        }
        let dejafait: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_rh_compteur_mvt WHERE etablissement_id = $1 AND type_id = $2 \
                AND origine = 'prise' AND source_id = $3)",
        )
        .bind(etab)
        .bind(type_id)
        .bind(absence)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if dejafait {
            return Err(conflit("ce congé est déjà décompté"));
        }
        // Un congé hors solde positif : avertissement, pas blocage (le juriste tranche) — le solde peut donc devenir négatif.
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_compteur_mvt (id, etablissement_id, salarie_id, type_id, date_mvt, quantite_milli, origine, \
                    source_id, par_user_id, cree_le) VALUES ($1, $2, $3, $4, $5, $6, 'prise', $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(salarie)
        .bind(type_id)
        .bind(du)
        .bind(-quantite)
        .bind(absence)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "conge_decompte",
            Some(salarie),
            Some(id),
            Some(code),
            maintenant,
        )
        .await?;
        let solde = solde_du(&mut tx, etab, salarie, type_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(SoldeDto {
            code: code.to_string(),
            libelle,
            unite,
            solde_milli: solde,
        })
    }

    /// Recrédite un congé décompté dont l'absence a été annulée au socle 15 (`rh.temps.gerer`) ; une seule fois.
    pub async fn rh_recrediter_conge_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        code: &str,
        absence: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<SoldeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhTempsGerer)
            .await?;
        self.rh_recrediter_interne(etab, actor, true, salarie, code, absence, maintenant)
            .await
    }

    /// Recrédit sans contrôle de droit (voir [`Self::rh_decompter_interne`]).
    pub(crate) async fn rh_recrediter_interne(
        &self,
        etab: Uuid,
        actor: Uuid,
        geste: bool,
        salarie: Uuid,
        code: &str,
        absence: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<SoldeDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_scalar::<_, bool>(
            "SELECT true FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        // Personne n'agit sur son propre temps de travail ni sur ses compteurs (R-RH41).
        if geste && est_soi_meme(&mut tx, etab, salarie, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        let etat: String = sqlx::query_scalar(
            "SELECT a.etat FROM ent_absp_absence a \
               JOIN ent_rh_salarie s ON s.etablissement_id = a.etablissement_id AND s.agent_id = a.agent_id \
              WHERE a.etablissement_id = $1 AND a.id = $2 AND s.id = $3",
        )
        .bind(etab)
        .bind(absence)
        .bind(salarie)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if etat != "annulee" {
            return Err(conflit("seule une absence annulée se recrédite"));
        }
        let (type_id, libelle, unite): (Uuid, String, String) = sqlx::query_as(
            "SELECT id, libelle, unite FROM ent_rh_compteur_type WHERE etablissement_id = $1 AND code = $2",
        )
        .bind(etab)
        .bind(code)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| refus("ce type de compteur n'est pas déclaré"))?;
        let prise: Option<(i64, DateTime<Utc>)> = sqlx::query_as(
            "SELECT quantite_milli, cree_le FROM ent_rh_compteur_mvt WHERE etablissement_id = $1 AND type_id = $2 \
                AND origine = 'prise' AND source_id = $3",
        )
        .bind(etab)
        .bind(type_id)
        .bind(absence)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (mut prise, prise_le) =
            prise.ok_or_else(|| conflit("ce congé n'a pas été décompté"))?;
        if code == "cp" {
            // Le mode a pu changer depuis le décompte : on rend l'équivalent dans le mode en vigueur.
            let (employeur, mode) = mode_conges(&mut tx, etab, salarie).await?;
            let alors: Option<String> = sqlx::query_scalar(
                "SELECT ancien FROM ent_rh_conges_mode WHERE etablissement_id = $1 AND employeur_id = $2 \
                    AND cree_le > $3 ORDER BY cree_le, id LIMIT 1",
            )
            .bind(etab)
            .bind(employeur)
            .bind(prise_le)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if let Some(alors) = alors {
                prise = -convertir_conges(-prise, &alors, &mode);
            }
        }
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_rh_compteur_mvt WHERE etablissement_id = $1 AND type_id = $2 \
                AND origine = 'correction' AND source_id = $3)",
        )
        .bind(etab)
        .bind(type_id)
        .bind(absence)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Err(conflit("ce congé est déjà recrédité"));
        }
        let jour = jour_etab(&mut tx, etab, maintenant).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_compteur_mvt (id, etablissement_id, salarie_id, type_id, date_mvt, quantite_milli, origine, \
                    source_id, motif, par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, 'correction', $7, 'congé annulé au socle 15', $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(salarie)
        .bind(type_id)
        .bind(jour)
        .bind(-prise)
        .bind(absence)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "conge_recredite",
            Some(salarie),
            Some(id),
            Some(code),
            maintenant,
        )
        .await?;
        let solde = solde_du(&mut tx, etab, salarie, type_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(SoldeDto {
            code: code.to_string(),
            libelle,
            unite,
            solde_milli: solde,
        })
    }

    /// Réglage proposé (RH22) : décompte des congés payés d'un employeur et fériés travaillés (`rh.parametrer`). Changer le
    /// mode d'un employeur qui a déjà des congés comptés n'est permis qu'en tête de la période d'acquisition en cours
    /// (1er juin), avant tout mouvement de cette période, avec une conversion confirmée : un mouvement de correction par
    /// salarié, rien n'est réécrit.
    pub async fn rh_regler_decompte_conges_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        employeur: Uuid,
        s: &DecompteCongesBody,
        maintenant: DateTime<Utc>,
    ) -> Result<EmployeurDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhParametrer)
            .await?;
        if ![CONGES_OUVRABLES, CONGES_OUVRES].contains(&s.mode.as_str()) {
            return Err(refus("mode de décompte : ouvrables ou ouvres"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ancien: String = sqlx::query_scalar(
            "SELECT conges_mode FROM ent_rh_employeur WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(employeur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let aujourd_hui: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1, $2)")
            .bind(etab)
            .bind(maintenant)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;

        // Fériés travaillés : codes connus du territoire ; un retrait se date.
        let connus = feries_etab(&mut tx, etab, aujourd_hui.year()..=aujourd_hui.year()).await?;
        if s.feries_travailles
            .iter()
            .any(|c| !connus.iter().any(|(_, k)| k == c))
        {
            return Err(refus("jour férié inconnu pour cet établissement"));
        }
        sqlx::query(
            "UPDATE ent_rh_ferie_travaille SET retire_par_user_id = $3, retire_le = $4 \
              WHERE etablissement_id = $1 AND employeur_id = $2 AND retire_le IS NULL AND NOT (code = ANY($5))",
        )
        .bind(etab)
        .bind(employeur)
        .bind(actor)
        .bind(maintenant)
        .bind(&s.feries_travailles)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for code in &s.feries_travailles {
            sqlx::query(
                "INSERT INTO ent_rh_ferie_travaille (id, etablissement_id, employeur_id, code, cree_par_user_id, cree_le) \
                 VALUES ($1, $2, $3, $4, $5, $6) \
                 ON CONFLICT (etablissement_id, employeur_id, code) WHERE retire_le IS NULL DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(employeur)
            .bind(code)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }

        if ancien != s.mode {
            // Les salariés sont verrouillés : aucun décompte ni acquisition ne passe pendant la conversion.
            let salaries: Vec<Uuid> = sqlx::query_scalar(
                "SELECT id FROM ent_rh_salarie WHERE etablissement_id = $1 AND employeur_id = $2 ORDER BY id FOR UPDATE",
            )
            .bind(etab)
            .bind(employeur)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let debut_periode = NaiveDate::from_ymd_opt(
                aujourd_hui.year() - i32::from(aujourd_hui.month() < 6),
                6,
                1,
            )
            .ok_or_else(|| refus("date invalide"))?;
            let soldes: Vec<(Uuid, Uuid, i64, bool)> = sqlx::query_as(
                "SELECT m.salarie_id, m.type_id, sum(m.quantite_milli)::BIGINT, \
                        bool_or(m.origine IN ('acquisition', 'prise') AND m.date_mvt >= $3) \
                   FROM ent_rh_compteur_mvt m \
                   JOIN ent_rh_compteur_type t ON t.etablissement_id = m.etablissement_id AND t.id = m.type_id \
                  WHERE m.etablissement_id = $1 AND t.code = 'cp' AND m.salarie_id = ANY($2) \
                  GROUP BY m.salarie_id, m.type_id",
            )
            .bind(etab)
            .bind(&salaries)
            .bind(debut_periode)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            if !soldes.is_empty() {
                if s.a_compter_du != Some(debut_periode) || soldes.iter().any(|x| x.3) {
                    return Err(conflit(
                        "le décompte ne change qu'au début d'une période d'acquisition (au 1er juin, avant toute \
                         acquisition ou prise de la période)",
                    ));
                }
                if !s.confirmer_conversion {
                    return Err(conflit(
                        "des soldes de congés existent : confirmez leur conversion",
                    ));
                }
            }
            let changement = Uuid::new_v4();
            let motif = if s.mode == CONGES_OUVRES {
                "décompte passé en jours ouvrés : solde converti (5/6)"
            } else {
                "décompte passé en jours ouvrables : solde converti (6/5)"
            };
            let mut convertis = 0i32;
            for (salarie, type_id, solde, _) in &soldes {
                let ecart = convertir_conges(*solde, &ancien, &s.mode) - solde;
                if ecart == 0 {
                    continue;
                }
                sqlx::query(
                    "INSERT INTO ent_rh_compteur_mvt (id, etablissement_id, salarie_id, type_id, date_mvt, quantite_milli, \
                            origine, source_id, motif, par_user_id, cree_le) \
                     VALUES ($1, $2, $3, $4, $5, $6, 'correction', $7, $8, $9, $10)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(salarie)
                .bind(type_id)
                .bind(debut_periode)
                .bind(ecart)
                .bind(changement)
                .bind(motif)
                .bind(actor)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                convertis += 1;
            }
            sqlx::query(
                "INSERT INTO ent_rh_conges_mode (id, etablissement_id, employeur_id, a_compter_du, ancien, nouveau, \
                        soldes_convertis, par_user_id, cree_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(changement)
            .bind(etab)
            .bind(employeur)
            .bind(debut_periode)
            .bind(&ancien)
            .bind(&s.mode)
            .bind(convertis)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "UPDATE ent_rh_employeur SET conges_mode = $3, modifie_le = $4 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(employeur)
            .bind(&s.mode)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        self.rh_employeurs_a(etab, actor, role)
            .await?
            .into_iter()
            .find(|e| e.id == employeur)
            .ok_or_else(introuvable)
    }

    /// Demande d'heure d'un salarié (`rh.temps.gerer`) : le salarié ne se saisit pas lui-même (R-RH22).
    pub async fn rh_demander_heure_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        s: &DemanderHeureBody,
        maintenant: DateTime<Utc>,
    ) -> Result<HeureDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhTempsGerer)
            .await?;
        if !["complementaire", "supplementaire"].contains(&s.nature.as_str()) {
            return Err(refus("nature d'heure inconnue"));
        }
        if !(1..=2400).contains(&s.duree_centi) {
            return Err(refus("durée hors limites (24 heures au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if s.le > jour_etab(&mut tx, etab, maintenant).await? + chrono::Duration::days(31) {
            return Err(refus(
                "une heure ne se demande pas plus d'un mois à l'avance",
            ));
        }
        sqlx::query_scalar::<_, bool>(
            "SELECT true FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if est_soi_meme(&mut tx, etab, salarie, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_heure (id, etablissement_id, salarie_id, le, nature, duree_centi, attestee, \
                    demande_par_user_id, demande_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(salarie)
        .bind(s.le)
        .bind(&s.nature)
        .bind(s.duree_centi)
        .bind(s.attestee)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23505") => {
                conflit("cette heure est déjà demandée pour ce jour")
            }
            e => db(e),
        })?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            if s.attestee {
                "heure_attestee"
            } else {
                "heure_demandee"
            },
            Some(salarie),
            Some(id),
            Some(&s.nature),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(HeureDto {
            id,
            salarie_id: salarie,
            le: s.le,
            nature: s.nature.clone(),
            duree_centi: s.duree_centi,
            etat: "demandee".into(),
            attestee: s.attestee,
        })
    }

    /// Valide ou refuse une heure demandée (`rh.temps.valider`) : jamais pour soi-même, refus motivé.
    pub async fn rh_decider_heure_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        heure: Uuid,
        s: &DecisionBody,
        maintenant: DateTime<Utc>,
    ) -> Result<HeureDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhTempsValider)
            .await?;
        let motif = s.motif.as_deref().map(str::trim).filter(|m| !m.is_empty());
        if !s.accepter && !motif.is_some_and(|m| texte_ok(m, 3, 200)) {
            return Err(refus("un refus est motivé (3 à 200 caractères)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (salarie, etat): (Uuid, String) = sqlx::query_as(
            "SELECT salarie_id, etat FROM ent_rh_heure WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(heure)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if est_soi_meme(&mut tx, etab, salarie, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        if etat != "demandee" {
            return Err(conflit("cette heure est déjà décidée"));
        }
        let nouvel = if s.accepter { "validee" } else { "refusee" };
        let l: LigneHeure = sqlx::query_as(&format!(
            "UPDATE ent_rh_heure SET etat = $3, decide_par_user_id = $4, decide_le = $5, motif_refus = $6 \
              WHERE etablissement_id = $1 AND id = $2 RETURNING {COLS_HEURE}"
        ))
        .bind(etab)
        .bind(heure)
        .bind(nouvel)
        .bind(actor)
        .bind(maintenant)
        .bind(if s.accepter { None } else { motif })
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            if s.accepter {
                "heure_validee"
            } else {
                "heure_refusee"
            },
            Some(salarie),
            Some(heure),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(heure_dto(l))
    }

    /// Annule une heure demandée ou validée (`rh.temps.gerer`) ; elle sort de la paie, rien ne s'efface.
    pub async fn rh_annuler_heure_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        heure: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<HeureDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhTempsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (salarie, etat): (Uuid, String) = sqlx::query_as(
            "SELECT salarie_id, etat FROM ent_rh_heure WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(heure)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        // Personne n'agit sur son propre temps de travail ni sur ses compteurs (R-RH41).
        if est_soi_meme(&mut tx, etab, salarie, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        if !["demandee", "validee"].contains(&etat.as_str()) {
            return Err(conflit("cette heure ne s'annule plus"));
        }
        let l: LigneHeure = sqlx::query_as(&format!(
            "UPDATE ent_rh_heure SET etat = 'annulee' WHERE etablissement_id = $1 AND id = $2 RETURNING {COLS_HEURE}"
        ))
        .bind(etab)
        .bind(heure)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "heure_annulee",
            Some(salarie),
            Some(heure),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(heure_dto(l))
    }

    /// Heures d'un salarié sur un mois (`rh.temps.gerer` ou `rh.dossier.lire`).
    pub async fn rh_heures_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        mois: NaiveDate,
    ) -> Result<Vec<HeureDto>, EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::RhTempsGerer)
            .await
            .is_err()
        {
            self.fin_exiger(etab, actor, role, Action::RhDossierLire)
                .await?;
        }
        let debut = premier_du_mois(mois);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<LigneHeure> = sqlx::query_as(&format!(
            "SELECT {COLS_HEURE} FROM ent_rh_heure WHERE etablissement_id = $1 AND salarie_id = $2 \
                AND le >= $3 AND le < ($3::date + interval '1 month')::date ORDER BY le, demande_le"
        ))
        .bind(etab)
        .bind(salarie)
        .bind(debut)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(heure_dto).collect())
    }

    /// Propose la régularisation de fin de période d'un régime annualisé **terminé** (`rh.temps.gerer`) ; une seule par
    /// régime. Les heures faites sont les acquisitions du compteur `heures_annualisees` datées dans la période.
    pub async fn rh_proposer_regularisation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        regime: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<RegularisationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhTempsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (salarie, du, au, annuelles): (Uuid, NaiveDate, Option<NaiveDate>, Option<i64>) = sqlx::query_as(
            "SELECT k.salarie_id, r.du, r.au, r.heures_annuelles_milli FROM ent_rh_regime_temps r \
               JOIN ent_rh_contrat k ON k.etablissement_id = r.etablissement_id AND k.id = r.contrat_id \
              WHERE r.etablissement_id = $1 AND r.id = $2 AND r.annualise",
        )
        .bind(etab)
        .bind(regime)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| refus("la régularisation concerne un régime annualisé"))?;
        let au = au.ok_or_else(|| conflit("la période d'annualisation n'est pas terminée"))?;
        if au >= jour_etab(&mut tx, etab, maintenant).await? {
            return Err(conflit("la période d'annualisation n'est pas terminée"));
        }
        let annuelles = annuelles.ok_or_else(|| refus("régime sans heures annuelles"))?;
        // Les heures dues sont celles de la période du régime, pas d'une année entière.
        let annuelles = crate::paie_rh13e::proratiser_periode(annuelles, du, au);
        let faites: i64 = sqlx::query_scalar(
            "SELECT COALESCE(sum(m.quantite_milli), 0)::BIGINT FROM ent_rh_compteur_mvt m \
               JOIN ent_rh_compteur_type t ON t.etablissement_id = m.etablissement_id AND t.id = m.type_id \
              WHERE m.etablissement_id = $1 AND m.salarie_id = $2 AND t.code = 'heures_annualisees' \
                AND m.origine = 'acquisition' AND m.date_mvt BETWEEN $3 AND $4",
        )
        .bind(etab)
        .bind(salarie)
        .bind(du)
        .bind(au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let ecart = ecart_annualisation(annuelles, faites);
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_regularisation_periode (id, etablissement_id, salarie_id, regime_id, heures_annuelles_milli, \
                    heures_faites_milli, ecart_milli, propose_par_user_id, propose_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(salarie)
        .bind(regime)
        .bind(annuelles)
        .bind(faites)
        .bind(ecart)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23505") => {
                conflit("une régularisation existe déjà pour cette période")
            }
            e => db(e),
        })?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "regularisation_proposee",
            Some(salarie),
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(RegularisationDto {
            id,
            salarie_id: salarie,
            regime_id: regime,
            heures_annuelles_milli: annuelles,
            heures_faites_milli: faites,
            ecart_milli: ecart,
            etat: "proposee".into(),
        })
    }

    /// Applique ou refuse une régularisation proposée (`rh.temps.valider`) : motivé, jamais pour soi-même, une seule fois.
    pub async fn rh_decider_regularisation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        regularisation: Uuid,
        s: &DecisionBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RegularisationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhTempsValider)
            .await?;
        let motif = s.motif.as_deref().map(str::trim).filter(|m| !m.is_empty());
        if !motif.is_some_and(|m| texte_ok(m, 3, 200)) {
            return Err(refus("la décision est motivée (3 à 200 caractères)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (salarie, etat): (Uuid, String) = sqlx::query_as(
            "SELECT salarie_id, etat FROM ent_rh_regularisation_periode WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(regularisation)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if est_soi_meme(&mut tx, etab, salarie, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        if etat != "proposee" {
            return Err(conflit("cette régularisation est déjà décidée"));
        }
        let nouvel = if s.accepter { "appliquee" } else { "refusee" };
        let l: LigneRegul = sqlx::query_as(&format!(
            "UPDATE ent_rh_regularisation_periode SET etat = $3, decide_par_user_id = $4, decide_le = $5, motif = $6 \
              WHERE etablissement_id = $1 AND id = $2 RETURNING {COLS_REGUL}"
        ))
        .bind(etab)
        .bind(regularisation)
        .bind(nouvel)
        .bind(actor)
        .bind(maintenant)
        .bind(motif)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            if s.accepter {
                "regularisation_appliquee"
            } else {
                "regularisation_refusee"
            },
            Some(salarie),
            Some(regularisation),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(regul_dto(l))
    }

    /// Régularisations d'un salarié (`rh.temps.gerer` ou `rh.dossier.lire`).
    pub async fn rh_regularisations_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
    ) -> Result<Vec<RegularisationDto>, EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::RhTempsGerer)
            .await
            .is_err()
        {
            self.fin_exiger(etab, actor, role, Action::RhDossierLire)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<LigneRegul> = sqlx::query_as(&format!(
            "SELECT {COLS_REGUL} FROM ent_rh_regularisation_periode WHERE etablissement_id = $1 AND salarie_id = $2 \
              ORDER BY propose_le, id"
        ))
        .bind(etab)
        .bind(salarie)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(regul_dto).collect())
    }
}

async fn solde_du(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    salarie: Uuid,
    type_id: Uuid,
) -> Result<i64, EntDbError> {
    sqlx::query_scalar(
        "SELECT COALESCE(sum(quantite_milli), 0)::BIGINT FROM ent_rh_compteur_mvt \
          WHERE etablissement_id = $1 AND salarie_id = $2 AND type_id = $3",
    )
    .bind(etab)
    .bind(salarie)
    .bind(type_id)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Cas calculés à la main (calendrier 2026-2027).
#[cfg(test)]
mod tests_decompte_cp {
    use super::*;

    fn h(a: i32, m: u32, j: u32, heure: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(a, m, j)
            .unwrap()
            .and_hms_opt(heure, 0, 0)
            .unwrap()
    }
    fn nov(j: u32, de: u32, a: u32) -> Intervalle {
        (h(2026, 11, j, de), h(2026, 11, j, a))
    }
    /// (ouvrables, ouvrés), fériés chômés : 11/11, 15/8, 25/12, 1/1.
    fn compte(i: &[Intervalle]) -> (i64, i64) {
        let chomes = [(2026, 8, 15), (2026, 11, 11), (2026, 12, 25), (2027, 1, 1)]
            .into_iter()
            .map(|(a, m, j)| NaiveDate::from_ymd_opt(a, m, j).unwrap())
            .collect();
        (
            decompte_cp(i, CONGES_OUVRABLES, &chomes),
            decompte_cp(i, CONGES_OUVRES, &chomes),
        )
    }

    #[test]
    fn semaines_vendredis_et_feries() {
        // Lundi 2 au vendredi 6 : reprise le 9, samedi compté en ouvrables.
        assert_eq!(
            compte(&[(h(2026, 11, 2, 0), h(2026, 11, 7, 0))]),
            (6000, 5000)
        );
        assert_eq!(
            compte(&[(h(2026, 11, 9, 0), h(2026, 11, 14, 0))]),
            (5000, 4000)
        );
        assert_eq!(compte(&[nov(6, 8, 18)]), (2000, 1000));
        // Férié un samedi : en ouvrés, jamais plus que les 5/6 des ouvrables.
        assert_eq!(
            compte(&[(h(2026, 8, 10, 0), h(2026, 8, 15, 0))]),
            (5000, 4166)
        );
        // Noël et jour de l'an : 10 ouvrables, 8 ouvrés.
        assert_eq!(
            compte(&[(h(2026, 12, 21, 0), h(2027, 1, 2, 0))]),
            (10000, 8000)
        );
    }

    #[test]
    fn demi_journees_aux_extremites() {
        assert_eq!(compte(&[nov(2, 13, 18)]), (500, 500));
        assert_eq!(
            compte(&[(h(2026, 11, 5, 13), h(2026, 11, 6, 18))]),
            (2500, 1500)
        );
        assert_eq!(
            compte(&[(h(2026, 11, 2, 8), h(2026, 11, 4, 12))]),
            (2500, 2500)
        );
        assert_eq!(
            compte(&[(h(2026, 11, 6, 13), h(2026, 11, 9, 18))]),
            (2500, 1500)
        );
        assert_eq!(compte(&[nov(2, 8, 12), nov(2, 14, 18)]), (1000, 1000));
    }

    #[test]
    fn plages_discontinues() {
        assert_eq!(compte(&[nov(2, 8, 18), nov(5, 8, 18)]), (2000, 2000));
        assert_eq!(compte(&[nov(6, 8, 18), nov(9, 8, 18)]), (3000, 2000));
        assert_eq!(
            compte(&(2..=6).map(|j| nov(j, 8, 18)).collect::<Vec<_>>()),
            (6000, 5000)
        );
        // Demi-journées de jours qui se suivent : seules les demi-journées prises comptent.
        assert_eq!(
            compte(&[nov(2, 8, 12), nov(3, 8, 12), nov(4, 8, 12)]),
            (1500, 1500)
        );
        assert_eq!(compte(&[nov(2, 14, 18), nov(3, 14, 18)]), (1000, 1000));
        assert_eq!(compte(&[nov(2, 8, 18), nov(3, 8, 12)]), (1500, 1500));
        assert_eq!(compte(&[nov(2, 14, 18), nov(3, 8, 18)]), (1500, 1500));
    }
}
