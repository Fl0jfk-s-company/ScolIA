//! Socle 48 (comptabilité), lot CG4b (suite) : **régie d'avances** (CGA-170, CGA-187, S-4815, migration 3103).
//!
//! Une régie confie une avance à un **régisseur désigné** pour de petites dépenses en espèces. Chaque dépense est plafonnée (150 € par
//! défaut, S-4815), ne peut dépasser les espèces attendues en caisse, et doit être **justifiée par une photo** dans le délai de la régie
//! (48 h par défaut, CGA-187) : passé ce délai le régisseur ne peut plus saisir de dépense tant qu'un justificatif manque, et le comptable
//! peut le relancer (relances espacées de 24 h, trois au plus). Le comptable (`regie.gerer`) valide la dépense en choisissant le compte de
//! charge, ou la refuse avec un motif ; une dépense refusée reste à la charge du régisseur jusqu'à sa régularisation. Personne ne valide
//! sa propre dépense (R-CG23). Rien ne se supprime : une dépense s'annule avec un motif, une régie se clôture (l'avance restante est
//! alors restituée à la banque).
//!
//! Écritures (validées à l'instant, schémas créés au premier usage) : avance ou reconstitution = débit 543000 / crédit 512000 ; restitution
//! = débit 512000 / crédit 543000 ; dépense validée = débit du compte de charge / crédit 543000, à la date de la dépense.
//! Hors de ce lot : régie des collectivités publiques (CG12), billetterie de caisse (530000), rapprochement des tickets par OCR.

use crate::cahier::FichierDepot;
use crate::comptabilite::{entite_id, geste, valider_une};
use crate::comptabilite_demandes::introuvable;
use crate::comptabilite_fournisseurs::{compteur, jour_paris_db};
use crate::internat_nuit::{conflit, db, refus};
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use ent_auth::Action;
use ent_object::presign::{Disposition, LinkSpec, PresignError};
use ent_object::upload::UsageFichier;
use ent_object::ObjectStore;
use ent_types::comptabilite::{FaitComptable, ImputationFait};
use ent_types::comptabilite_regie::*;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

/// Durée de vie maximale d'un lien de justificatif (secondes).
const TTL_MAX_LIEN_SECS: u64 = 300;
/// Une dépense ne remonte pas plus loin que ce nombre de jours.
const ANCIENNETE_MAX_JOURS: i64 = 31;
/// Relances d'un justificatif manquant : au plus, et espacées d'au moins 24 h.
const RELANCES_MAX: i16 = 3;

// ───────────────────────── Règles pures (testées sans base) ─────────────────────────

/// Échéance du justificatif : saisie + délai de la régie.
pub(crate) fn echeance(cree_le: DateTime<Utc>, delai_heures: i32) -> DateTime<Utc> {
    cree_le + Duration::hours(i64::from(delai_heures))
}

/// Vrai si le justificatif manque après l'échéance, ou s'il a été déposé après elle.
pub(crate) fn est_en_retard(
    etat: &str,
    echeance: DateTime<Utc>,
    depose_le: Option<DateTime<Utc>>,
    maintenant: DateTime<Utc>,
) -> bool {
    match depose_le {
        Some(d) => d > echeance,
        None => etat == "a_justifier" && maintenant > echeance,
    }
}

/// Espèces qui doivent se trouver en caisse.
pub(crate) fn especes_attendues(solde_comptable: i64, en_attente: i64, refusees: i64) -> i64 {
    solde_comptable - en_attente - refusees
}

/// Plus grande dépense saisissable : le plafond par dépense, dans la limite des espèces attendues.
pub(crate) fn disponible_depense(plafond_depense: i64, especes: i64) -> i64 {
    plafond_depense.min(especes).max(0)
}

/// Une relance est due : justificatif manquant et échu, moins de trois relances, dernière relance vieille de 24 h au moins.
pub(crate) fn relance_due(
    etat: &str,
    echeance: DateTime<Utc>,
    nb: i16,
    derniere: Option<DateTime<Utc>>,
    maintenant: DateTime<Utc>,
) -> bool {
    etat == "a_justifier"
        && maintenant > echeance
        && nb < RELANCES_MAX
        && derniere.is_none_or(|d| maintenant - d >= Duration::hours(24))
}

fn motif_valide(m: &str) -> Result<String, EntDbError> {
    let m = m.trim();
    if m.is_empty() || m.chars().count() > 300 {
        return Err(refus("motif : 1 à 300 caractères"));
    }
    Ok(m.to_string())
}

fn texte_court(t: &str, max: usize, champ: &'static str) -> Result<String, EntDbError> {
    let t = t.trim();
    if t.is_empty() || t.chars().count() > max {
        return Err(refus(champ));
    }
    Ok(t.to_string())
}

// ───────────────────────── Lectures ─────────────────────────

#[derive(FromRow)]
struct RegieLigne {
    id: Uuid,
    code: String,
    libelle: String,
    regisseur_user_id: Uuid,
    plafond_avance_centimes: i64,
    plafond_depense_centimes: i64,
    delai_justificatif_heures: i32,
    etat: String,
    cree_le: DateTime<Utc>,
    clos_le: Option<DateTime<Utc>>,
    motif_cloture: Option<String>,
}

/// Séparation des tâches : le gestionnaire ne se désigne pas régisseur et ne manie pas sa propre régie (argent, plafonds, clôture).
/// Un second compte du même individu ne vaut pas une autre personne.
async fn pas_soi_meme(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    regisseur: Uuid,
) -> Result<(), EntDbError> {
    if crate::individu::meme_individu(conn, etab, regisseur, actor).await? {
        return Err(refus(
            "séparation des tâches : une autre personne habilitée doit agir sur la régie dont vous êtes régisseur",
        ));
    }
    Ok(())
}

const COLONNES_REGIE: &str = "id, code, libelle, regisseur_user_id, plafond_avance_centimes, plafond_depense_centimes, delai_justificatif_heures, etat, cree_le, clos_le, motif_cloture";

struct Soldes {
    comptable: i64,
    en_attente: i64,
    refusees: i64,
    nb_a_justifier: i64,
    nb_en_retard: i64,
    avance: bool,
}

async fn soldes(
    conn: &mut PgConnection,
    etab: Uuid,
    regie: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<Soldes, EntDbError> {
    let (mouv, avance): (i64, bool) = sqlx::query_as(
        "SELECT COALESCE(sum(CASE WHEN nature = 'restitution' THEN -montant_centimes ELSE montant_centimes END), 0)::bigint, \
                COALESCE(bool_or(nature = 'avance_initiale'), false) \
           FROM ent_cg_regie_mouvement WHERE etablissement_id = $1 AND regie_id = $2",
    )
    .bind(etab)
    .bind(regie)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let (validees, attente, refusees, nb_a_justifier, nb_retard): (i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT COALESCE(sum(montant_centimes) FILTER (WHERE etat = 'validee'), 0)::bigint, \
                COALESCE(sum(montant_centimes) FILTER (WHERE etat IN ('a_justifier', 'a_valider')), 0)::bigint, \
                COALESCE(sum(montant_centimes) FILTER (WHERE etat = 'refusee'), 0)::bigint, \
                count(*) FILTER (WHERE etat = 'a_justifier'), \
                count(*) FILTER (WHERE etat = 'a_justifier' AND echeance_justificatif < $3) \
           FROM ent_cg_regie_depense WHERE etablissement_id = $1 AND regie_id = $2",
    )
    .bind(etab)
    .bind(regie)
    .bind(maintenant)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(Soldes {
        comptable: mouv - validees,
        en_attente: attente,
        refusees,
        nb_a_justifier,
        nb_en_retard: nb_retard,
        avance,
    })
}

fn regie_dto(r: RegieLigne, s: &Soldes) -> RegieDto {
    let especes = especes_attendues(s.comptable, s.en_attente, s.refusees);
    RegieDto {
        id: r.id,
        code: r.code,
        libelle: r.libelle,
        regisseur_user_id: r.regisseur_user_id,
        plafond_avance_centimes: r.plafond_avance_centimes,
        plafond_depense_centimes: r.plafond_depense_centimes,
        delai_justificatif_heures: r.delai_justificatif_heures,
        etat: r.etat,
        cree_le: r.cree_le,
        clos_le: r.clos_le,
        motif_cloture: r.motif_cloture,
        solde_comptable_centimes: s.comptable,
        en_attente_centimes: s.en_attente,
        refusees_centimes: s.refusees,
        especes_attendues_centimes: especes,
        disponible_depense_centimes: disponible_depense(r.plafond_depense_centimes, especes),
        a_reconstituer_centimes: if s.avance {
            (r.plafond_avance_centimes - s.comptable).max(0)
        } else {
            0
        },
        nb_a_justifier: s.nb_a_justifier as i32,
        nb_en_retard: s.nb_en_retard as i32,
        avance_consentie: s.avance,
    }
}

async fn regie_ligne(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<RegieLigne, EntDbError> {
    let sql = format!(
        "SELECT {COLONNES_REGIE} FROM ent_cg_regie WHERE etablissement_id = $1 AND id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    );
    sqlx::query_as::<_, RegieLigne>(&sql)
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

#[derive(FromRow)]
struct DepenseLigne {
    id: Uuid,
    regie_id: Uuid,
    regie_code: String,
    numero: String,
    date_depense: NaiveDate,
    montant_centimes: i64,
    libelle: String,
    commercant: Option<String>,
    etat: String,
    saisi_par_user_id: Uuid,
    cree_le: DateTime<Utc>,
    echeance_justificatif: DateTime<Utc>,
    justificatif_cle_objet: Option<String>,
    justificatif_mime: Option<String>,
    justificatif_depose_le: Option<DateTime<Utc>>,
    compte_charge_numero: Option<String>,
    ecriture_id: Option<Uuid>,
    decide_par_user_id: Option<Uuid>,
    decide_le: Option<DateTime<Utc>>,
    motif: Option<String>,
    nb_relances: i16,
}

const SELECT_DEPENSE: &str = "SELECT d.id, d.regie_id, r.code AS regie_code, d.numero, d.date_depense, d.montant_centimes, d.libelle, d.commercant, d.etat, \
    d.saisi_par_user_id, d.cree_le, d.echeance_justificatif, d.justificatif_cle_objet, d.justificatif_mime, d.justificatif_depose_le, \
    d.compte_charge_numero, d.ecriture_id, d.decide_par_user_id, d.decide_le, d.motif, d.nb_relances \
    FROM ent_cg_regie_depense d JOIN ent_cg_regie r ON r.etablissement_id = d.etablissement_id AND r.id = d.regie_id";

fn depense_dto(d: DepenseLigne, maintenant: DateTime<Utc>) -> DepenseRegieDto {
    DepenseRegieDto {
        en_retard: est_en_retard(
            &d.etat,
            d.echeance_justificatif,
            d.justificatif_depose_le,
            maintenant,
        ),
        a_justificatif: d.justificatif_cle_objet.is_some(),
        id: d.id,
        regie_id: d.regie_id,
        regie_code: d.regie_code,
        numero: d.numero,
        date_depense: d.date_depense,
        montant_centimes: d.montant_centimes,
        libelle: d.libelle,
        commercant: d.commercant,
        etat: d.etat,
        saisi_par_user_id: d.saisi_par_user_id,
        cree_le: d.cree_le,
        echeance_justificatif: d.echeance_justificatif,
        justificatif_mime: d.justificatif_mime,
        justificatif_depose_le: d.justificatif_depose_le,
        compte_charge_numero: d.compte_charge_numero,
        ecriture_id: d.ecriture_id,
        decide_par_user_id: d.decide_par_user_id,
        decide_le: d.decide_le,
        motif: d.motif,
        nb_relances: d.nb_relances,
    }
}

async fn depense_ligne(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<DepenseLigne, EntDbError> {
    // Le verrou porte sur la dépense seule (FOR UPDATE OF), la régie étant verrouillée par l'appelant.
    let sql = format!(
        "{SELECT_DEPENSE} WHERE d.etablissement_id = $1 AND d.id = $2{}",
        if verrou { " FOR UPDATE OF d" } else { "" }
    );
    sqlx::query_as::<_, DepenseLigne>(&sql)
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

// ───────────────────────── Comptabilisation ─────────────────────────

async fn compte_id(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    numero: &str,
) -> Result<Uuid, EntDbError> {
    sqlx::query_scalar("SELECT id FROM ent_cg_compte WHERE etablissement_id = $1 AND entite_id = $2 AND numero = $3")
        .bind(etab)
        .bind(entite)
        .bind(numero)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(|| conflit("compte de régie absent du plan (543000 ou 512000) : écriture impossible"))
}

/// Crée à la demande le schéma d'un fait de régie (les entités existantes n'ont pas reçu ces schémas à leur création).
/// `lignes` : (rôle, sens, numéro du compte fixe — `None` quand le compte vient du fait).
async fn assurer_schema(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    type_fait: &str,
    libelle: &str,
    journal_type: &str,
    lignes: &[(&str, &str, Option<&str>)],
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_cg_schema WHERE etablissement_id = $1 AND entite_id = $2 AND type_fait = $3)")
        .bind(etab)
        .bind(entite)
        .bind(type_fait)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    if existe {
        return Ok(());
    }
    let sid = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_cg_schema (id, etablissement_id, entite_id, type_fait, libelle, journal_type, version, du, cree_le) \
         VALUES ($1, $2, $3, $4, $5, $6, 1, DATE '2000-01-01', $7)",
    )
    .bind(sid)
    .bind(etab)
    .bind(entite)
    .bind(type_fait)
    .bind(libelle)
    .bind(journal_type)
    .bind(le)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    for (i, (role, sens, numero)) in lignes.iter().enumerate() {
        let cid = match numero {
            Some(n) => Some(compte_id(conn, etab, entite, n).await?),
            None => None,
        };
        sqlx::query(
            "INSERT INTO ent_cg_schema_ligne (id, etablissement_id, schema_id, ordre, role_montant, sens, source_compte, compte_id, optionnel) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, false)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(sid)
        .bind(i as i16 + 1)
        .bind(role)
        .bind(sens)
        .bind(if cid.is_some() { "fixe" } else { "fait" })
        .bind(cid)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(())
}

// ───────────────────────── Service ─────────────────────────

/// Niveau d'accès de l'acteur : (gère, dépense, lit).
struct Acces {
    gere: bool,
    depense: bool,
    lit: bool,
}

impl PgEnt {
    async fn regie_acces(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<Acces, EntDbError> {
        let gere = self
            .a_action_etablissement(etab, actor, role, Action::RegieGerer)
            .await?;
        let depense = self
            .a_action_etablissement(etab, actor, role, Action::RegieDepenser)
            .await?;
        let lit = gere
            || self
                .a_action_etablissement(etab, actor, role, Action::ComptabiliteLire)
                .await?;
        if !(gere || depense || lit) {
            return Err(EntDbError::Forbidden);
        }
        Ok(Acces { gere, depense, lit })
    }

    async fn regie_exiger_gestion(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::RegieGerer])
            .await
    }

    /// Les régies visibles : toutes pour qui gère ou lit la comptabilité, la sienne pour le régisseur.
    pub async fn cg_regies_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<RegieDto>, EntDbError> {
        let a = self.regie_acces(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = format!(
            "SELECT {COLONNES_REGIE} FROM ent_cg_regie WHERE etablissement_id = $1 {} ORDER BY etat, code",
            if a.lit { "" } else { "AND regisseur_user_id = $2" }
        );
        let q = sqlx::query_as::<_, RegieLigne>(&sql).bind(etab);
        let q = if a.lit { q } else { q.bind(actor) };
        let lignes = q.fetch_all(&mut *tx).await.map_err(db)?;
        let mut out = Vec::with_capacity(lignes.len());
        for l in lignes {
            let s = soldes(&mut tx, etab, l.id, maintenant).await?;
            out.push(regie_dto(l, &s));
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    pub async fn cg_regie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<RegieDto, EntDbError> {
        let a = self.regie_acces(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = regie_ligne(&mut tx, etab, id, false).await?;
        if !a.lit && l.regisseur_user_id != actor {
            return Err(introuvable());
        }
        let s = soldes(&mut tx, etab, id, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(regie_dto(l, &s))
    }

    async fn regisseur_valide(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        user: Uuid,
    ) -> Result<(), EntDbError> {
        let role: Option<String> = sqlx::query_scalar("SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND etat = 'ouvert'")
            .bind(etab)
            .bind(user)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
        let Some(role) = role else {
            return Err(refus(
                "le régisseur doit être un membre actif de l'établissement",
            ));
        };
        if !self
            .a_action_etablissement(etab, user, &role, Action::RegieDepenser)
            .await?
        {
            return Err(refus(
                "le régisseur désigné doit détenir le droit regie.depenser",
            ));
        }
        Ok(())
    }

    /// Crée une régie et désigne son régisseur (`regie.gerer`).
    pub async fn cg_creer_regie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerRegieBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RegieDto, EntDbError> {
        self.regie_exiger_gestion(etab, actor, role).await?;
        let code = b.code.trim().to_uppercase();
        if code.is_empty()
            || code.len() > 20
            || !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            || code.starts_with('-')
        {
            return Err(refus("code : 1 à 20 lettres, chiffres ou tirets"));
        }
        let libelle = texte_court(&b.libelle, 120, "libellé : 1 à 120 caractères")?;
        let plafond_depense = b
            .plafond_depense_centimes
            .unwrap_or(PLAFOND_DEPENSE_DEFAUT_CENTIMES);
        let delai = b
            .delai_justificatif_heures
            .unwrap_or(DELAI_JUSTIFICATIF_DEFAUT_HEURES);
        if b.plafond_avance_centimes <= 0
            || plafond_depense <= 0
            || plafond_depense > b.plafond_avance_centimes
        {
            return Err(refus(
                "plafonds : positifs, le plafond par dépense ne dépasse pas le plafond d'avance",
            ));
        }
        if !(1..=720).contains(&delai) {
            return Err(refus("délai de justificatif : 1 à 720 heures"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        pas_soi_meme(&mut tx, etab, actor, b.regisseur_user_id).await?;
        let entite = entite_id(&mut tx, etab).await?;
        self.regisseur_valide(&mut tx, etab, b.regisseur_user_id)
            .await?;
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_cg_regie (id, etablissement_id, entite_id, code, libelle, regisseur_user_id, plafond_avance_centimes, \
                plafond_depense_centimes, delai_justificatif_heures, cree_par_user_id, cree_le, maj_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $11)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(&code)
        .bind(&libelle)
        .bind(b.regisseur_user_id)
        .bind(b.plafond_avance_centimes)
        .bind(plafond_depense)
        .bind(delai)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await;
        if let Err(e) = r {
            return Err(match &e {
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => {
                    if d.constraint()
                        .is_some_and(|c| c.contains("regisseur_actif"))
                    {
                        conflit("ce régisseur a déjà une régie active")
                    } else {
                        conflit("ce code de régie existe déjà")
                    }
                }
                _ => db(e),
            });
        }
        geste(
            &mut tx,
            etab,
            actor,
            "regie_creee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let l = regie_ligne(&mut tx, etab, id, false).await?;
        let s = soldes(&mut tx, etab, id, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(regie_dto(l, &s))
    }

    /// Modifie le libellé, les plafonds, le délai ou le régisseur (`regie.gerer`).
    pub async fn cg_modifier_regie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ModifierRegieBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RegieDto, EntDbError> {
        self.regie_exiger_gestion(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = regie_ligne(&mut tx, etab, id, true).await?;
        if l.etat != "active" {
            return Err(conflit("une régie clôturée ne change plus"));
        }
        let libelle = match &b.libelle {
            Some(t) => texte_court(t, 120, "libellé : 1 à 120 caractères")?,
            None => l.libelle.clone(),
        };
        let avance = b
            .plafond_avance_centimes
            .unwrap_or(l.plafond_avance_centimes);
        let depense = b
            .plafond_depense_centimes
            .unwrap_or(l.plafond_depense_centimes);
        let delai = b
            .delai_justificatif_heures
            .unwrap_or(l.delai_justificatif_heures);
        if avance <= 0 || depense <= 0 || depense > avance {
            return Err(refus(
                "plafonds : positifs, le plafond par dépense ne dépasse pas le plafond d'avance",
            ));
        }
        if !(1..=720).contains(&delai) {
            return Err(refus("délai de justificatif : 1 à 720 heures"));
        }
        let regisseur = b.regisseur_user_id.unwrap_or(l.regisseur_user_id);
        // Ni modifier sa propre régie (plafonds), ni s'en désigner régisseur.
        pas_soi_meme(&mut tx, etab, actor, l.regisseur_user_id).await?;
        pas_soi_meme(&mut tx, etab, actor, regisseur).await?;
        if regisseur != l.regisseur_user_id {
            let en_cours: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_cg_regie_depense WHERE etablissement_id = $1 AND regie_id = $2 AND etat IN ('a_justifier', 'a_valider', 'refusee'))",
            )
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if en_cours {
                return Err(conflit("changement de régisseur impossible : des dépenses attendent leur justificatif, leur validation ou leur régularisation"));
            }
            self.regisseur_valide(&mut tx, etab, regisseur).await?;
        }
        let r = sqlx::query(
            "UPDATE ent_cg_regie SET libelle = $3, regisseur_user_id = $4, plafond_avance_centimes = $5, plafond_depense_centimes = $6, \
                delai_justificatif_heures = $7, maj_le = $8 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&libelle)
        .bind(regisseur)
        .bind(avance)
        .bind(depense)
        .bind(delai)
        .bind(maintenant)
        .execute(&mut *tx)
        .await;
        if let Err(e) = r {
            return Err(match &e {
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => {
                    conflit("ce régisseur a déjà une régie active")
                }
                _ => db(e),
            });
        }
        if regisseur != l.regisseur_user_id {
            geste(
                &mut tx,
                etab,
                actor,
                "regie_regisseur_designe",
                Some(id),
                Some(&regisseur.to_string()),
                maintenant,
            )
            .await?;
        }
        let l = regie_ligne(&mut tx, etab, id, false).await?;
        let s = soldes(&mut tx, etab, id, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(regie_dto(l, &s))
    }

    /// Consent l'avance initiale, reconstitue l'avance ou en restitue une part. `nature` : `avance_initiale`, `reconstitution` ou `restitution`.
    async fn regie_mouvement(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        actor: Uuid,
        l: &RegieLigne,
        nature: &str,
        montant: i64,
        reference: Option<String>,
        maintenant: DateTime<Utc>,
    ) -> Result<MouvementRegieDto, EntDbError> {
        if montant <= 0 {
            return Err(refus("le montant est strictement positif (en centimes)"));
        }
        let entite = entite_id(conn, etab).await?;
        let s = soldes(conn, etab, l.id, maintenant).await?;
        match nature {
            "avance_initiale" => {
                if s.avance {
                    return Err(conflit(
                        "l'avance initiale est déjà consentie : reconstituer l'avance",
                    ));
                }
                if montant > l.plafond_avance_centimes {
                    return Err(conflit("l'avance dépasse le plafond d'avance de la régie"));
                }
            }
            "reconstitution" => {
                if !s.avance {
                    return Err(conflit(
                        "aucune avance consentie : consentir l'avance initiale d'abord",
                    ));
                }
                if montant > l.plafond_avance_centimes - s.comptable {
                    return Err(conflit(
                        "la reconstitution dépasse l'écart au plafond d'avance",
                    ));
                }
            }
            _ => {
                if montant > especes_attendues(s.comptable, s.en_attente, s.refusees) {
                    return Err(conflit(
                        "la restitution dépasse les espèces attendues en caisse",
                    ));
                }
            }
        }
        let (type_fait, libelle, journal, lignes): (
            &str,
            &str,
            &str,
            [(&str, &str, Option<&str>); 2],
        ) = if nature == "restitution" {
            (
                "regie_restitution",
                "Régie d'avances : restitution",
                "banque",
                [
                    ("montant", "D", Some("512000")),
                    ("montant", "C", Some("543000")),
                ],
            )
        } else {
            (
                "regie_avance",
                "Régie d'avances : avance consentie",
                "banque",
                [
                    ("montant", "D", Some("543000")),
                    ("montant", "C", Some("512000")),
                ],
            )
        };
        assurer_schema(
            conn, etab, entite, type_fait, libelle, journal, &lignes, maintenant,
        )
        .await?;
        let jour = jour_paris_db(conn, maintenant).await?;
        let id = Uuid::new_v4();
        let fait = FaitComptable {
            type_fait: type_fait.into(),
            fait_id: id,
            version: 1,
            date_fait: jour,
            date_piece: Some(jour),
            piece_ref: Some(
                reference
                    .clone()
                    .unwrap_or_else(|| format!("REGIE-{}", l.code)),
            ),
            libelle: format!("{libelle} {}", l.code).chars().take(200).collect(),
            journal_code: None,
            parallele: false,
            imputations: vec![ImputationFait {
                role: "montant".into(),
                montant_centimes: montant,
                compte_numero: None,
                tiers_id: None,
            }],
        };
        let e = self
            .cg_comptabiliser_conn(conn, etab, actor, &fait, false, maintenant)
            .await?;
        valider_une(conn, etab, actor, e.id, maintenant).await?;
        sqlx::query(
            "INSERT INTO ent_cg_regie_mouvement (id, etablissement_id, regie_id, nature, montant_centimes, date_mouvement, reference, ecriture_id, cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(l.id)
        .bind(nature)
        .bind(montant)
        .bind(jour)
        .bind(&reference)
        .bind(e.id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        let action = match nature {
            "avance_initiale" => "regie_avance_consentie",
            "reconstitution" => "regie_reconstituee",
            _ => "regie_restitution",
        };
        geste(conn, etab, actor, action, Some(l.id), None, maintenant).await?;
        Ok(MouvementRegieDto {
            id,
            nature: nature.into(),
            montant_centimes: montant,
            date_mouvement: jour,
            reference,
            ecriture_id: e.id,
            cree_par_user_id: actor,
            cree_le: maintenant,
        })
    }

    async fn regie_mouvement_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        nature: &str,
        b: &MouvementBody,
        maintenant: DateTime<Utc>,
    ) -> Result<MouvementRegieDto, EntDbError> {
        self.regie_exiger_gestion(etab, actor, role).await?;
        let reference = match b
            .reference
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty())
        {
            Some(r) if r.chars().count() > 80 => {
                return Err(refus("référence : 80 caractères au plus"))
            }
            Some(r) => Some(r.to_string()),
            None => None,
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = regie_ligne(&mut tx, etab, id, true).await?;
        if l.etat != "active" {
            return Err(conflit("une régie clôturée ne change plus"));
        }
        pas_soi_meme(&mut tx, etab, actor, l.regisseur_user_id).await?;
        let m = self
            .regie_mouvement(
                &mut tx,
                etab,
                actor,
                &l,
                nature,
                b.montant_centimes,
                reference,
                maintenant,
            )
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(m)
    }

    pub async fn cg_regie_consentir_avance_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &MouvementBody,
        maintenant: DateTime<Utc>,
    ) -> Result<MouvementRegieDto, EntDbError> {
        self.regie_mouvement_a(etab, actor, role, id, "avance_initiale", b, maintenant)
            .await
    }

    pub async fn cg_regie_reconstituer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &MouvementBody,
        maintenant: DateTime<Utc>,
    ) -> Result<MouvementRegieDto, EntDbError> {
        self.regie_mouvement_a(etab, actor, role, id, "reconstitution", b, maintenant)
            .await
    }

    pub async fn cg_regie_restituer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &MouvementBody,
        maintenant: DateTime<Utc>,
    ) -> Result<MouvementRegieDto, EntDbError> {
        self.regie_mouvement_a(etab, actor, role, id, "restitution", b, maintenant)
            .await
    }

    pub async fn cg_regie_mouvements_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<MouvementRegieDto>, EntDbError> {
        let a = self.regie_acces(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = regie_ligne(&mut tx, etab, id, false).await?;
        if !a.lit && l.regisseur_user_id != actor {
            return Err(introuvable());
        }
        let rows: Vec<(Uuid, String, i64, NaiveDate, Option<String>, Uuid, Uuid, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, nature, montant_centimes, date_mouvement, reference, ecriture_id, cree_par_user_id, cree_le FROM ent_cg_regie_mouvement \
              WHERE etablissement_id = $1 AND regie_id = $2 ORDER BY cree_le, id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(
                |(
                    id,
                    nature,
                    montant_centimes,
                    date_mouvement,
                    reference,
                    ecriture_id,
                    cree_par_user_id,
                    cree_le,
                )| MouvementRegieDto {
                    id,
                    nature,
                    montant_centimes,
                    date_mouvement,
                    reference,
                    ecriture_id,
                    cree_par_user_id,
                    cree_le,
                },
            )
            .collect())
    }

    /// Clôture la régie : plus aucune dépense en attente ni refusée ; l'avance restante est restituée à la banque.
    pub async fn cg_clore_regie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &MotifBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RegieDto, EntDbError> {
        self.regie_exiger_gestion(etab, actor, role).await?;
        let motif = motif_valide(&b.motif)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = regie_ligne(&mut tx, etab, id, true).await?;
        if l.etat != "active" {
            return Err(conflit("la régie est déjà clôturée"));
        }
        pas_soi_meme(&mut tx, etab, actor, l.regisseur_user_id).await?;
        let s = soldes(&mut tx, etab, id, maintenant).await?;
        if s.en_attente != 0 || s.refusees != 0 {
            return Err(conflit("clôture impossible : des dépenses attendent leur justificatif, leur validation ou leur régularisation"));
        }
        if s.comptable > 0 {
            self.regie_mouvement(
                &mut tx,
                etab,
                actor,
                &l,
                "restitution",
                s.comptable,
                Some("clôture".into()),
                maintenant,
            )
            .await?;
        }
        sqlx::query("UPDATE ent_cg_regie SET etat = 'close', clos_par_user_id = $3, clos_le = $4, motif_cloture = $5, maj_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(maintenant)
            .bind(&motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "regie_cloturee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let l = regie_ligne(&mut tx, etab, id, false).await?;
        let s = soldes(&mut tx, etab, id, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(regie_dto(l, &s))
    }

    // ── Dépenses ──

    /// Contrôle et écrit la photo du justificatif ; rend (clé, empreinte, type, taille). L'objet est écrit avant la ligne qui le référence.
    async fn regie_stocker_justificatif(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        f: &FichierDepot,
    ) -> Result<(String, String, String, i64), EntDbError> {
        // Le type vient de la signature binaire et de la politique, jamais du client ; la clé est produite ici (NJ-29, NJ-38).
        let valide = self
            .politique_fichiers()
            .valider(
                UsageFichier::Document,
                &f.nom,
                Some(&f.mime_type),
                &f.contenu,
            )
            .map_err(EntDbError::Fichier)?;
        let cle = ObjectStore::key_for(etab, "regie", Uuid::new_v4(), valide.extension);
        let info = self.objet_put(&cle, &f.contenu).await?;
        crate::objets::enregistrer_objet(&mut *conn, etab, &info, Some(valide.mime)).await?;
        Ok((
            cle,
            ent_object::sha256_hex(&f.contenu),
            valide.mime.to_string(),
            f.contenu.len() as i64,
        ))
    }

    /// Saisit une petite dépense (`regie.depenser`, régisseur désigné de la régie).
    pub async fn cg_saisir_depense_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        regie_id: Uuid,
        b: &SaisirDepenseBody,
        fichier: Option<FichierDepot>,
        maintenant: DateTime<Utc>,
    ) -> Result<DepenseRegieDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::RegieDepenser])
            .await?;
        let libelle = texte_court(&b.libelle, 200, "libellé : 1 à 200 caractères")?;
        let commercant = match b
            .commercant
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
        {
            Some(c) if c.chars().count() > 120 => {
                return Err(refus("commerçant : 120 caractères au plus"))
            }
            Some(c) => Some(c.to_string()),
            None => None,
        };
        if b.montant_centimes <= 0 {
            return Err(refus("le montant est strictement positif (en centimes)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = regie_ligne(&mut tx, etab, regie_id, true).await?;
        // Seul le régisseur désigné saisit ; pour les autres la régie « n'existe pas ».
        if l.regisseur_user_id != actor {
            return Err(introuvable());
        }
        if l.etat != "active" {
            return Err(conflit("la régie est clôturée"));
        }
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        if b.date_depense > jour {
            return Err(refus("la date de la dépense n'est pas dans le futur"));
        }
        if b.date_depense < jour - Duration::days(ANCIENNETE_MAX_JOURS) {
            return Err(refus(
                "dépense trop ancienne (31 jours au plus) : la signaler au comptable",
            ));
        }
        if b.montant_centimes > l.plafond_depense_centimes {
            return Err(conflit(
                "la dépense dépasse le plafond par dépense de la régie",
            ));
        }
        let s = soldes(&mut tx, etab, regie_id, maintenant).await?;
        if !s.avance {
            return Err(conflit("aucune avance consentie à cette régie"));
        }
        if s.nb_en_retard > 0 {
            return Err(conflit("des justificatifs manquent après le délai : les photographier avant de saisir une nouvelle dépense"));
        }
        if b.montant_centimes > especes_attendues(s.comptable, s.en_attente, s.refusees) {
            return Err(conflit(
                "la dépense dépasse les espèces attendues en caisse : demander une reconstitution",
            ));
        }
        let entite = entite_id(&mut tx, etab).await?;
        let n = compteur(
            &mut tx,
            etab,
            entite,
            &format!("regie_depense:{}", jour.year()),
        )
        .await?;
        let numero = format!("RD-{}-{n:05}", jour.year());
        let id = Uuid::new_v4();
        let echeance = echeance(maintenant, l.delai_justificatif_heures);
        let just = match &fichier {
            Some(f) => Some(self.regie_stocker_justificatif(&mut tx, etab, f).await?),
            None => None,
        };
        sqlx::query(
            "INSERT INTO ent_cg_regie_depense (id, etablissement_id, regie_id, numero, date_depense, montant_centimes, libelle, commercant, etat, \
                saisi_par_user_id, cree_le, echeance_justificatif, justificatif_cle_objet, justificatif_sha256, justificatif_mime, justificatif_taille, \
                justificatif_depose_le, justificatif_depose_par_user_id, maj_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $11)",
        )
        .bind(id)
        .bind(etab)
        .bind(regie_id)
        .bind(&numero)
        .bind(b.date_depense)
        .bind(b.montant_centimes)
        .bind(&libelle)
        .bind(&commercant)
        .bind(if just.is_some() { "a_valider" } else { "a_justifier" })
        .bind(actor)
        .bind(maintenant)
        .bind(echeance)
        .bind(just.as_ref().map(|j| j.0.clone()))
        .bind(just.as_ref().map(|j| j.1.clone()))
        .bind(just.as_ref().map(|j| j.2.clone()))
        .bind(just.as_ref().map(|j| j.3))
        .bind(just.as_ref().map(|_| maintenant))
        .bind(just.as_ref().map(|_| actor))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "regie_depense_saisie",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = depense_ligne(&mut tx, etab, id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(depense_dto(d, maintenant))
    }

    /// Dépose (ou remplace, tant que la dépense n'est pas validée) la photo du justificatif.
    pub async fn cg_deposer_justificatif_regie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        fichier: FichierDepot,
        maintenant: DateTime<Utc>,
    ) -> Result<DepenseRegieDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::RegieDepenser])
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d0 = depense_ligne(&mut tx, etab, id, false).await?;
        regie_ligne(&mut tx, etab, d0.regie_id, true).await?;
        let d = depense_ligne(&mut tx, etab, id, true).await?;
        if d.saisi_par_user_id != actor {
            return Err(introuvable());
        }
        if !matches!(d.etat.as_str(), "a_justifier" | "a_valider" | "refusee") {
            return Err(conflit("cette dépense n'accepte plus de justificatif"));
        }
        let (cle, sha, mime, taille) = self
            .regie_stocker_justificatif(&mut tx, etab, &fichier)
            .await?;
        // Une dépense refusée qui reçoit un nouveau justificatif repasse en contrôle ; une dépense « à valider » reste en contrôle.
        sqlx::query(
            "UPDATE ent_cg_regie_depense SET justificatif_cle_objet = $3, justificatif_sha256 = $4, justificatif_mime = $5, justificatif_taille = $6, \
                justificatif_depose_le = $7, justificatif_depose_par_user_id = $8, etat = 'a_valider', maj_le = $7 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&cle)
        .bind(&sha)
        .bind(&mime)
        .bind(taille)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "regie_justificatif_depose",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = depense_ligne(&mut tx, etab, id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(depense_dto(d, maintenant))
    }

    pub async fn cg_depenses_regie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        f: &FiltreDepensesRegie,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<DepenseRegieDto>, EntDbError> {
        let a = self.regie_acces(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = format!(
            "{SELECT_DEPENSE} WHERE d.etablissement_id = $1 AND ($2::uuid IS NULL OR d.regie_id = $2) AND ($3::text IS NULL OR d.etat = $3) \
             AND ($4 OR r.regisseur_user_id = $5) ORDER BY d.cree_le DESC, d.id LIMIT 500"
        );
        let lignes = sqlx::query_as::<_, DepenseLigne>(&sql)
            .bind(etab)
            .bind(f.regie_id)
            .bind(f.etat.as_deref())
            .bind(a.lit)
            .bind(actor)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|d| depense_dto(d, maintenant))
            .collect())
    }

    /// Verrouille la régie puis la dépense d'une décision du comptable.
    async fn depense_a_decider(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
    ) -> Result<(RegieLigne, DepenseLigne), EntDbError> {
        let d0 = depense_ligne(conn, etab, id, false).await?;
        let r = regie_ligne(conn, etab, d0.regie_id, true).await?;
        let d = depense_ligne(conn, etab, id, true).await?;
        Ok((r, d))
    }

    /// Valide la dépense : compte de charge choisi, écriture débit charge / crédit 543000 validée (`regie.gerer`, jamais sur sa propre dépense).
    pub async fn cg_valider_depense_regie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ValiderDepenseBody,
        maintenant: DateTime<Utc>,
    ) -> Result<DepenseRegieDto, EntDbError> {
        self.regie_exiger_gestion(etab, actor, role).await?;
        let compte = b.compte_charge_numero.trim().to_string();
        if compte.len() != 6
            || !compte.starts_with('6')
            || !compte.chars().all(|c| c.is_ascii_digit())
        {
            return Err(refus("compte de charge : six chiffres, classe 6"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (r, d) = self.depense_a_decider(&mut tx, etab, id).await?;
        if crate::individu::meme_individu(&mut tx, etab, d.saisi_par_user_id, actor).await?
            || crate::individu::meme_individu(&mut tx, etab, r.regisseur_user_id, actor).await?
        {
            return Err(conflit(
                "personne ne valide sa propre dépense (séparation des tâches)",
            ));
        }
        if d.etat != "a_valider" || d.justificatif_cle_objet.is_none() {
            return Err(conflit("seule une dépense justifiée, à valider, se valide"));
        }
        let entite = entite_id(&mut tx, etab).await?;
        compte_id(&mut tx, etab, entite, &compte)
            .await
            .map_err(|_| conflit("compte de charge absent du plan comptable"))?;
        assurer_schema(
            &mut tx,
            etab,
            entite,
            "regie_depense",
            "Régie d'avances : dépense justifiée",
            "od",
            &[("montant", "D", None), ("montant", "C", Some("543000"))],
            maintenant,
        )
        .await?;
        let fait = FaitComptable {
            type_fait: "regie_depense".into(),
            fait_id: d.id,
            version: 1,
            date_fait: d.date_depense,
            date_piece: Some(d.date_depense),
            piece_ref: Some(d.numero.clone()),
            libelle: format!("Régie {} {} {}", r.code, d.numero, d.libelle)
                .chars()
                .take(200)
                .collect(),
            journal_code: None,
            parallele: false,
            imputations: vec![ImputationFait {
                role: "montant".into(),
                montant_centimes: d.montant_centimes,
                compte_numero: Some(compte.clone()),
                tiers_id: None,
            }],
        };
        let e = self
            .cg_comptabiliser_conn(&mut tx, etab, actor, &fait, false, maintenant)
            .await?;
        valider_une(&mut tx, etab, actor, e.id, maintenant).await?;
        sqlx::query(
            "UPDATE ent_cg_regie_depense SET etat = 'validee', compte_charge_numero = $3, ecriture_id = $4, decide_par_user_id = $5, decide_le = $6, maj_le = $6 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&compte)
        .bind(e.id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "regie_depense_validee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = depense_ligne(&mut tx, etab, id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(depense_dto(d, maintenant))
    }

    /// Refuse la dépense (justificatif manquant, illisible ou dépense non admise) ; elle reste à la charge du régisseur jusqu'à sa régularisation.
    pub async fn cg_refuser_depense_regie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &MotifBody,
        maintenant: DateTime<Utc>,
    ) -> Result<DepenseRegieDto, EntDbError> {
        self.regie_exiger_gestion(etab, actor, role).await?;
        let motif = motif_valide(&b.motif)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (r, d) = self.depense_a_decider(&mut tx, etab, id).await?;
        if !matches!(d.etat.as_str(), "a_justifier" | "a_valider") {
            return Err(conflit("seule une dépense en attente se refuse"));
        }
        sqlx::query("UPDATE ent_cg_regie_depense SET etat = 'refusee', motif = $3, decide_par_user_id = $4, decide_le = $5, maj_le = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&motif)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "regie_depense_refusee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        notifier_personne(
            &mut tx,
            EnvoiAPlanifier {
                etablissement_id: etab,
                user_id: r.regisseur_user_id,
                kind: "regie",
                titre: "Dépense de régie refusée",
                corps: "Une dépense de votre régie a été refusée : ouvrez-la pour lire le motif.",
                eleve_id: None,
                notification_id: None,
                source_type: "systeme",
                source_id: id,
                cle_dedup: format!("regierefus:{id}"),
                droit_requis: None,
                regroupable: false,
                canaux_voulus: &["email", "push"],
            },
            Uuid::new_v4(),
            maintenant,
        )
        .await?;
        let d = depense_ligne(&mut tx, etab, id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(depense_dto(d, maintenant))
    }

    /// Constate que le régisseur a couvert une dépense refusée (reversement en caisse) : aucune écriture, la dépense est soldée.
    pub async fn cg_regulariser_depense_regie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &MotifBody,
        maintenant: DateTime<Utc>,
    ) -> Result<DepenseRegieDto, EntDbError> {
        self.regie_exiger_gestion(etab, actor, role).await?;
        let motif = motif_valide(&b.motif)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (r, d) = self.depense_a_decider(&mut tx, etab, id).await?;
        if crate::individu::meme_individu(&mut tx, etab, d.saisi_par_user_id, actor).await?
            || crate::individu::meme_individu(&mut tx, etab, r.regisseur_user_id, actor).await?
        {
            return Err(conflit(
                "personne ne régularise sa propre dépense (séparation des tâches)",
            ));
        }
        if d.etat != "refusee" {
            return Err(conflit("seule une dépense refusée se régularise"));
        }
        sqlx::query("UPDATE ent_cg_regie_depense SET etat = 'regularisee', motif = $3, decide_par_user_id = $4, decide_le = $5, maj_le = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&motif)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "regie_depense_regularisee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = depense_ligne(&mut tx, etab, id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(depense_dto(d, maintenant))
    }

    /// Annule une dépense saisie par erreur : son régisseur ou le comptable, avec un motif, tant qu'elle n'est pas validée.
    pub async fn cg_annuler_depense_regie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &MotifBody,
        maintenant: DateTime<Utc>,
    ) -> Result<DepenseRegieDto, EntDbError> {
        let a = self.regie_acces(etab, actor, role).await?;
        let motif = motif_valide(&b.motif)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (r, d) = self.depense_a_decider(&mut tx, etab, id).await?;
        let proprietaire = a.depense && d.saisi_par_user_id == actor;
        if !a.gere && !proprietaire {
            return Err(introuvable());
        }
        if !matches!(d.etat.as_str(), "a_justifier" | "a_valider") {
            return Err(conflit("seule une dépense en attente s'annule"));
        }
        if !a.gere && d.etat == "a_justifier" && maintenant > d.echeance_justificatif {
            return Err(conflit("le délai de justificatif est dépassé : seul le comptable annule ou refuse cette dépense"));
        }
        if a.gere
            && !proprietaire
            && (crate::individu::meme_individu(&mut tx, etab, d.saisi_par_user_id, actor).await?
                || crate::individu::meme_individu(&mut tx, etab, r.regisseur_user_id, actor)
                    .await?)
        {
            return Err(conflit(
                "personne n'annule sa propre dépense en tant que comptable (séparation des tâches)",
            ));
        }
        sqlx::query("UPDATE ent_cg_regie_depense SET etat = 'annulee', motif = $3, decide_par_user_id = $4, decide_le = $5, maj_le = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&motif)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "regie_depense_annulee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = depense_ligne(&mut tx, etab, id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(depense_dto(d, maintenant))
    }

    /// Lien court pré-signé vers la photo du justificatif : comptable, lecteur de la comptabilité ou régisseur de la régie.
    pub async fn cg_lien_justificatif_regie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<LienJustificatifRegieDto, EntDbError> {
        let a = self.regie_acces(etab, actor, role).await?;
        if !self.presigner().is_enabled() || self.presigner().ttl_secs() > TTL_MAX_LIEN_SECS {
            return Err(EntDbError::LiensIndisponibles);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = depense_ligne(&mut tx, etab, id, false).await?;
        let regisseur: Uuid = sqlx::query_scalar(
            "SELECT regisseur_user_id FROM ent_cg_regie WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(d.regie_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !a.lit && regisseur != actor {
            return Err(introuvable());
        }
        let (Some(cle), Some(mime)) = (d.justificatif_cle_objet, d.justificatif_mime) else {
            return Err(EntDbError::FichierAbsent);
        };
        let ext = cle
            .rsplit_once('.')
            .map(|(_, e)| e)
            .unwrap_or("bin")
            .to_string();
        let link = self
            .presigner()
            .issue(
                &LinkSpec {
                    key: cle.clone(),
                    user_id: actor,
                    etablissement_id: etab,
                    disposition: Disposition::Attachment,
                    // Nom générique : le nom d'origine n'est jamais conservé (minimisation).
                    filename: format!("justificatif-{}.{ext}", d.numero),
                    mime,
                },
                ent_object::presign::now_unix(),
            )
            .map_err(|e| match e {
                PresignError::Disabled => EntDbError::LiensIndisponibles,
                _ => EntDbError::FichierAbsent,
            })?;
        if !self.objet_existe(&cle).await? {
            return Err(EntDbError::FichierAbsent);
        }
        tx.commit().await.map_err(db)?;
        Ok(LienJustificatifRegieDto {
            url: link.url,
            expires_at: link.expires_at,
        })
    }

    /// Relance les régisseurs dont un justificatif manque après l'échéance (CGA-187) : trois relances au plus, espacées de 24 h.
    /// Idempotent : un second appel dans la journée ne relance personne.
    pub async fn cg_relancer_retards_regie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<RelancesRegieDto, EntDbError> {
        self.regie_exiger_gestion(etab, actor, role).await?;
        self.regie_relancer(etab, Some(actor), maintenant).await
    }

    /// Relance sans acteur : appelée par une tâche planifiée du serveur.
    pub async fn cg_relancer_retards_regie_systeme(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<RelancesRegieDto, EntDbError> {
        self.regie_relancer(etab, None, maintenant).await
    }

    async fn regie_relancer(
        &self,
        etab: Uuid,
        actor: Option<Uuid>,
        maintenant: DateTime<Utc>,
    ) -> Result<RelancesRegieDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let candidates: Vec<(Uuid, Uuid, DateTime<Utc>, i16, Option<DateTime<Utc>>, String, Uuid)> = sqlx::query_as(
            "SELECT d.id, r.regisseur_user_id, d.echeance_justificatif, d.nb_relances, d.derniere_relance_le, d.etat, d.regie_id \
               FROM ent_cg_regie_depense d JOIN ent_cg_regie r ON r.etablissement_id = d.etablissement_id AND r.id = d.regie_id \
              WHERE d.etablissement_id = $1 AND d.etat = 'a_justifier' AND d.echeance_justificatif < $2 AND d.nb_relances < $3 AND r.etat = 'active' \
              ORDER BY d.echeance_justificatif, d.id FOR UPDATE OF d",
        )
        .bind(etab)
        .bind(maintenant)
        .bind(RELANCES_MAX)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut n = 0;
        for (id, regisseur, ech, nb, derniere, etat, _) in candidates {
            if !relance_due(&etat, ech, nb, derniere, maintenant) {
                continue;
            }
            let numero = nb + 1;
            sqlx::query("UPDATE ent_cg_regie_depense SET nb_relances = $3, derniere_relance_le = $4, maj_le = $4 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(numero)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            notifier_personne(
                &mut tx,
                EnvoiAPlanifier {
                    etablissement_id: etab,
                    user_id: regisseur,
                    kind: "regie",
                    titre: "Justificatif de régie à photographier",
                    corps: "Une dépense de votre régie attend son justificatif : photographiez le ticket dans l'ENT.",
                    eleve_id: None,
                    notification_id: None,
                    source_type: "systeme",
                    source_id: id,
                    cle_dedup: format!("regierelance:{id}:{numero}"),
                    droit_requis: None,
                    regroupable: false,
                    canaux_voulus: &["email", "push"],
                },
                Uuid::new_v4(),
                maintenant,
            )
            .await?;
            n += 1;
        }
        if n > 0 {
            if let Some(a) = actor {
                geste(
                    &mut tx,
                    etab,
                    a,
                    "regie_relances",
                    None,
                    Some(&n.to_string()),
                    maintenant,
                )
                .await?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(RelancesRegieDto { nb_relancees: n })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn t(h: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 14, h, 0, 0).unwrap()
    }

    #[test]
    fn echeance_est_la_saisie_plus_le_delai() {
        assert_eq!(
            echeance(t(9), 48),
            Utc.with_ymd_and_hms(2026, 12, 16, 9, 0, 0).unwrap()
        );
        assert_eq!(echeance(t(9), 1), t(10));
    }

    #[test]
    fn retard_selon_le_depot_ou_l_absence() {
        let e = t(10);
        assert!(
            !est_en_retard("a_justifier", e, None, t(9)),
            "avant l'échéance : pas en retard"
        );
        assert!(
            est_en_retard("a_justifier", e, None, t(11)),
            "manquant après l'échéance"
        );
        assert!(
            !est_en_retard("a_valider", e, Some(t(9)), t(23)),
            "déposé à temps"
        );
        assert!(
            est_en_retard("a_valider", e, Some(t(12)), t(13)),
            "déposé après l'échéance"
        );
        assert!(
            !est_en_retard("refusee", e, None, t(23)),
            "une dépense refusée n'est plus relancée"
        );
    }

    #[test]
    fn especes_et_disponible() {
        assert_eq!(especes_attendues(30_000, 4_000, 1_000), 25_000);
        assert_eq!(
            disponible_depense(15_000, 25_000),
            15_000,
            "plafond par dépense"
        );
        assert_eq!(
            disponible_depense(15_000, 6_000),
            6_000,
            "limité aux espèces"
        );
        assert_eq!(disponible_depense(15_000, -500), 0, "jamais négatif");
    }

    #[test]
    fn relance_espacee_de_24_heures_et_plafonnee() {
        let e = t(10);
        assert!(
            !relance_due("a_justifier", e, 0, None, t(9)),
            "avant l'échéance"
        );
        assert!(relance_due("a_justifier", e, 0, None, t(11)));
        let j1 = Utc.with_ymd_and_hms(2026, 12, 15, 11, 0, 0).unwrap();
        assert!(
            !relance_due("a_justifier", e, 1, Some(t(11)), t(23)),
            "moins de 24 h depuis la dernière"
        );
        assert!(relance_due("a_justifier", e, 1, Some(t(11)), j1));
        assert!(
            !relance_due("a_justifier", e, 3, Some(t(11)), j1 + Duration::days(5)),
            "trois relances au plus"
        );
        assert!(
            !relance_due("a_valider", e, 0, None, j1),
            "une dépense déjà justifiée n'est pas relancée"
        );
    }

    #[test]
    fn motifs_et_textes_bornes() {
        assert!(motif_valide("  ").is_err());
        assert!(motif_valide(&"x".repeat(301)).is_err());
        assert_eq!(
            motif_valide(" ticket illisible ").unwrap(),
            "ticket illisible"
        );
        assert!(texte_court("", 10, "x").is_err());
        assert!(texte_court("abcdefghijk", 10, "x").is_err());
    }
}
