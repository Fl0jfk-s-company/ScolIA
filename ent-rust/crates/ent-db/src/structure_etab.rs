//! Socle 5, lot S2 : profil de l'établissement, fuseau, préréglages, paramètres versionnés et
//! journal de structure (`05_STRUCTURE.md` §9.1, STR-01 à STR-04, STR-10).
//!
//! Règles du lot :
//! * **droits côté serveur** : lecture = `referentiel.lire`, écriture = `referentiel.gerer`
//!   (direction, administratif, administrateur ; l'action dédiée `etablissement.parametrer` du §13.2
//!   n'existe pas encore dans le catalogue, `referentiel.gerer` en est le raccourci prévu) ;
//! * **cloisonnement** : l'établissement vient de l'acteur, jamais d'un paramètre de requête ;
//!   les écritures passent par `TenantTx` (RLS) ;
//! * **aucune création implicite** : lire le profil ou les paramètres n'écrit rien ; les valeurs
//!   par défaut sont servies par le code, la première écriture crée la ligne ;
//! * **journal en ajout seul** (`ent_structure_journal`) pour toute modification, avec avant/après ;
//! * **fuseau** : source unique `ent_etablissement_parametre.fuseau` (migration 265) ; le module
//!   [`structure`] est le port que les autres socles lisent (`structure::fuseau`).

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use ent_auth::Action;
use ent_events::{AggregateKind, MetierEventDraft};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::outbox::Publier;
use crate::ref_commun::{conflit, db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Fuseau par défaut d'un établissement sans réglage (métropole).
pub const FUSEAU_DEFAUT: &str = "Europe/Paris";

pub const SECTEURS: [&str; 3] = ["public", "prive_sous_contrat", "prive_hors_contrat"];
pub const CONTRATS: [&str; 2] = ["association", "simple"];
pub const DEGRES: [&str; 3] = ["premier", "second", "post_bac"];
const JOURS: [&str; 7] = ["lun", "mar", "mer", "jeu", "ven", "sam", "dim"];
const DEMI_JOURNEES: [&str; 2] = ["matin", "apres_midi"];

// ───────────────────────── Port lu par les autres socles ─────────────────────────

/// Port `structure::…` du §6.3 : fonctions de lecture prenant la connexion/transaction de
/// l'appelant. **Point de branchement du socle 6 (lot P0)** : remplacer le « Europe/Paris » en
/// dur par `structure::fuseau` / `structure::aujourdhui` / `structure::heure_locale`.
pub mod structure {
    use super::*;

    /// Fuseau IANA de l'établissement (`Europe/Paris` s'il n'a rien réglé). Lecture seule.
    pub async fn fuseau(conn: &mut PgConnection, etab: Uuid) -> Result<String, EntDbError> {
        let f: Option<String> = sqlx::query_scalar(
            "SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(conn)
        .await
        .map_err(db)?;
        Ok(f.unwrap_or_else(|| FUSEAU_DEFAUT.to_string()))
    }

    /// Jour métier courant de l'établissement (calculé par la base, même source que `fuseau`).
    pub async fn aujourdhui(conn: &mut PgConnection, etab: Uuid) -> Result<NaiveDate, EntDbError> {
        sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
            .bind(etab)
            .fetch_one(conn)
            .await
            .map_err(db)
    }

    /// Heure murale d'un instant dans le fuseau de l'établissement.
    pub async fn heure_locale(
        conn: &mut PgConnection,
        etab: Uuid,
        instant: DateTime<Utc>,
    ) -> Result<NaiveDateTime, EntDbError> {
        sqlx::query_scalar(
            "SELECT $2::timestamptz AT TIME ZONE
                    COALESCE((SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1),
                             'Europe/Paris')",
        )
        .bind(etab)
        .bind(instant)
        .fetch_one(conn)
        .await
        .map_err(db)
    }

    /// Valeur effective d'un paramètre (défaut du registre si jamais modifié). Clé inconnue : erreur.
    pub async fn parametre(
        conn: &mut PgConnection,
        etab: Uuid,
        cle: &str,
    ) -> Result<Value, EntDbError> {
        let def = super::definition(cle).ok_or_else(invalide)?;
        let v: Option<Value> = sqlx::query_scalar(
            "SELECT ent_parametre_valeur_json(p) FROM ent_parametre p
              WHERE p.etablissement_id = $1 AND p.cle = $2 AND p.type_param IS NOT NULL",
        )
        .bind(etab)
        .bind(cle)
        .fetch_optional(conn)
        .await
        .map_err(db)?;
        Ok(v.unwrap_or_else(|| def.defaut.clone()))
    }

    /// Paramètre entier du registre (valeur de départ si l'établissement n'a rien réglé).
    pub async fn entier(
        conn: &mut PgConnection,
        etab: Uuid,
        cle: &str,
    ) -> Result<i64, EntDbError> {
        parametre(conn, etab, cle).await?.as_i64().ok_or_else(invalide)
    }

    /// Paramètre oui / non du registre.
    pub async fn booleen(
        conn: &mut PgConnection,
        etab: Uuid,
        cle: &str,
    ) -> Result<bool, EntDbError> {
        parametre(conn, etab, cle).await?.as_bool().ok_or_else(invalide)
    }
}

// ───────────────────────── Aides communes (journal, événements) ─────────────────────────

/// Écrit une ligne du journal de structure dans la transaction de l'écriture.
pub(crate) async fn journaliser(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    objet: &str,
    objet_ref: &str,
    action: &str,
    avant: Option<Value>,
    apres: Option<Value>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_structure_journal (id, etablissement_id, objet, objet_ref, action, avant, apres, par)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
    )
    .bind(Uuid::new_v4())
    .bind(a.etablissement_id)
    .bind(objet)
    .bind(objet_ref)
    .bind(action)
    .bind(avant)
    .bind(apres)
    .bind(a.user_id)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Publie un fait `referentiel.*` dans la transaction de l'écriture (même commit).
pub(crate) async fn publier(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    type_name: &str,
    aggregate_id: Uuid,
    payload: Value,
) -> Result<ent_events::MetierEvent, EntDbError> {
    Ok(conn
        .publier(MetierEventDraft {
            etablissement_id: a.etablissement_id,
            type_name: type_name.to_string(),
            aggregate: AggregateKind::Referentiel,
            aggregate_id,
            eleve_id: None,
            payload,
            actor_user_id: Some(a.user_id.to_string()),
        })
        .await?)
}

/// Texte facultatif : espaces retirés, vide = absent, trop long = refus.
pub(crate) fn net(v: Option<&str>, max: usize) -> Result<Option<String>, EntDbError> {
    match v.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) if s.chars().count() > max => Err(invalide()),
        Some(s) => Ok(Some(s.to_string())),
    }
}

/// Texte obligatoire de 1 à `max` caractères.
pub(crate) fn requis(v: &str, max: usize) -> Result<String, EntDbError> {
    net(Some(v), max)?.ok_or_else(invalide)
}

/// UAI : sept chiffres et une lettre majuscule (format seulement).
pub(crate) fn uai_valide(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 8 && b[..7].iter().all(u8::is_ascii_digit) && b[7].is_ascii_uppercase()
}

// ───────────────────────── Profil ─────────────────────────

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Profil {
    pub etablissement_id: Uuid,
    pub nom_officiel: String,
    pub nom_usage: Option<String>,
    pub logo_document_id: Option<Uuid>,
    pub uai: Option<String>,
    pub secteur: String,
    pub contrat_type: Option<String>,
    pub degres: Vec<String>,
    pub types: Vec<String>,
    pub academie_code: Option<String>,
    pub departement_code: Option<String>,
    pub zone_calendrier: Option<String>,
    pub regime_local: Option<String>,
    pub tutelle_libelle: Option<String>,
    pub adresse: Option<String>,
    pub telephone: Option<String>,
    pub courriel_contact: Option<String>,
    pub jours_ouvres: Value,
    pub profil_preregle: Option<String>,
    pub version: i32,
    pub modifie_par: Option<Uuid>,
    pub modifie_le: DateTime<Utc>,
    /// Fuseau IANA effectif (source : `ent_etablissement_parametre`, Europe/Paris par défaut).
    pub fuseau: String,
}

const COLONNES_PROFIL: &str = "p.etablissement_id, p.nom_officiel, p.nom_usage, p.logo_document_id, p.uai,
    p.secteur, p.contrat_type, p.degres, p.types, p.academie_code, p.departement_code, p.zone_calendrier,
    p.regime_local, p.tutelle_libelle, p.adresse, p.telephone, p.courriel_contact,
    ent_etablissement_jours_ouvres(p.etablissement_id) AS jours_ouvres,
    p.profil_preregle, p.version, p.modifie_par, p.modifie_le,
    COALESCE((SELECT f.fuseau FROM ent_etablissement_parametre f WHERE f.etablissement_id = p.etablissement_id),
             'Europe/Paris') AS fuseau";

/// Saisie complète du profil (remplacement). Le fuseau se règle à part ([`PgEnt::structure_fuseau_definir`]).
#[derive(Debug, Clone, Deserialize)]
pub struct ProfilSaisie {
    pub nom_officiel: String,
    pub nom_usage: Option<String>,
    pub logo_document_id: Option<Uuid>,
    pub uai: Option<String>,
    pub secteur: String,
    pub contrat_type: Option<String>,
    #[serde(default)]
    pub degres: Vec<String>,
    #[serde(default)]
    pub types: Vec<String>,
    pub academie_code: Option<String>,
    pub departement_code: Option<String>,
    pub zone_calendrier: Option<String>,
    pub regime_local: Option<String>,
    pub tutelle_libelle: Option<String>,
    pub adresse: Option<String>,
    pub telephone: Option<String>,
    pub courriel_contact: Option<String>,
    /// `{lun:[matin,apres_midi], mer:[matin], …}`. Absent : la semaine type actuelle est conservée.
    pub jours_ouvres: Option<Value>,
    /// Version lue par l'appelant ; si le profil a changé depuis, refus (conflit).
    pub version_attendue: Option<i32>,
}

/// Remplace la semaine type de l'établissement (table `ent_etablissement_jour_ouvre`, D-036).
/// `v` est validée par l'appelant ([`jours_ouvres_valides`]) ; le format est celui de l'API.
async fn ecrire_jours_ouvres(
    conn: &mut PgConnection,
    etab: Uuid,
    v: &Value,
) -> Result<(), EntDbError> {
    sqlx::query("DELETE FROM ent_etablissement_jour_ouvre WHERE etablissement_id = $1")
        .bind(etab)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    for jour in JOURS {
        let Some(dj) = v.get(jour).and_then(Value::as_array) else {
            continue;
        };
        let a = |d: &str| dj.iter().any(|x| x.as_str() == Some(d));
        sqlx::query(
            "INSERT INTO ent_etablissement_jour_ouvre (id, etablissement_id, jour, matin, apres_midi)
             VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(jour)
        .bind(a("matin"))
        .bind(a("apres_midi"))
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(())
}

/// Semaine type valide : au moins un jour, jours connus, demi-journées connues et sans doublon.
pub fn jours_ouvres_valides(v: &Value) -> bool {
    let Some(o) = v.as_object() else { return false };
    if o.is_empty() {
        return false;
    }
    o.iter().all(|(jour, dj)| {
        JOURS.contains(&jour.as_str())
            && dj.as_array().is_some_and(|a| {
                !a.is_empty()
                    && a.len() <= 2
                    && a.iter()
                        .all(|x| x.as_str().is_some_and(|s| DEMI_JOURNEES.contains(&s)))
                    && (a.len() == 1 || a[0] != a[1])
            })
    })
}

fn liste_fermee(v: &[String], permis: &[&str], max: usize) -> Result<Vec<String>, EntDbError> {
    let mut out: Vec<String> = Vec::new();
    for x in v {
        let x = x.trim();
        if x.is_empty() || x.chars().count() > 40 || (!permis.is_empty() && !permis.contains(&x)) {
            return Err(invalide());
        }
        if !out.iter().any(|y| y == x) {
            out.push(x.to_string());
        }
    }
    if out.len() > max {
        return Err(invalide());
    }
    Ok(out)
}

struct ProfilValide {
    nom_officiel: String,
    nom_usage: Option<String>,
    uai: Option<String>,
    secteur: String,
    contrat_type: Option<String>,
    degres: Vec<String>,
    types: Vec<String>,
    academie_code: Option<String>,
    departement_code: Option<String>,
    zone_calendrier: Option<String>,
    regime_local: Option<String>,
    tutelle_libelle: Option<String>,
    adresse: Option<String>,
    telephone: Option<String>,
    courriel_contact: Option<String>,
}

fn valider_profil(s: &ProfilSaisie) -> Result<ProfilValide, EntDbError> {
    let secteur = s.secteur.trim().to_string();
    if !SECTEURS.contains(&secteur.as_str()) {
        return Err(invalide());
    }
    let contrat_type = net(s.contrat_type.as_deref(), 20)?;
    if let Some(c) = &contrat_type {
        // Un contrat n'existe que pour le privé sous contrat.
        if secteur != "prive_sous_contrat" || !CONTRATS.contains(&c.as_str()) {
            return Err(invalide());
        }
    }
    let uai = net(s.uai.as_deref(), 8)?.map(|u| u.to_ascii_uppercase());
    if uai.as_deref().is_some_and(|u| !uai_valide(u)) {
        return Err(invalide());
    }
    let departement_code = net(s.departement_code.as_deref(), 3)?.map(|d| d.to_ascii_uppercase());
    if departement_code.as_deref().is_some_and(|d| {
        d.len() < 2
            || !d
                .bytes()
                .all(|c| c.is_ascii_digit() || c == b'A' || c == b'B')
    }) {
        return Err(invalide());
    }
    let regime_local = net(s.regime_local.as_deref(), 20)?;
    if regime_local
        .as_deref()
        .is_some_and(|r| r != "alsace_moselle")
    {
        return Err(invalide());
    }
    Ok(ProfilValide {
        nom_officiel: requis(&s.nom_officiel, 200)?,
        nom_usage: net(s.nom_usage.as_deref(), 200)?,
        uai,
        secteur,
        contrat_type,
        degres: liste_fermee(&s.degres, &DEGRES, 3)?,
        types: liste_fermee(&s.types, &[], 12)?,
        academie_code: net(s.academie_code.as_deref(), 16)?,
        departement_code,
        zone_calendrier: net(s.zone_calendrier.as_deref(), 32)?,
        regime_local,
        tutelle_libelle: net(s.tutelle_libelle.as_deref(), 200)?,
        adresse: net(s.adresse.as_deref(), 400)?,
        telephone: net(s.telephone.as_deref(), 32)?,
        courriel_contact: net(s.courriel_contact.as_deref(), 254)?,
    })
}

fn json_profil(p: &Profil) -> Value {
    json!({
        "nom_officiel": p.nom_officiel, "nom_usage": p.nom_usage, "uai": p.uai, "secteur": p.secteur,
        "contrat_type": p.contrat_type, "degres": p.degres, "types": p.types,
        "academie_code": p.academie_code, "departement_code": p.departement_code,
        "zone_calendrier": p.zone_calendrier, "regime_local": p.regime_local,
        "tutelle_libelle": p.tutelle_libelle, "adresse": p.adresse, "telephone": p.telephone,
        "courriel_contact": p.courriel_contact, "jours_ouvres": p.jours_ouvres,
        "profil_preregle": p.profil_preregle, "logo_document_id": p.logo_document_id,
        "version": p.version,
    })
}

async fn lire_profil(
    conn: &mut PgConnection,
    etab: Uuid,
    verrou: bool,
) -> Result<Option<Profil>, EntDbError> {
    let sql = format!(
        "SELECT {COLONNES_PROFIL} FROM ent_etablissement_profil p WHERE p.etablissement_id = $1{}",
        if verrou { " FOR UPDATE" } else { "" }
    );
    sqlx::query_as::<_, Profil>(&sql)
        .bind(etab)
        .fetch_optional(conn)
        .await
        .map_err(db)
}

/// Une ligne de journal, telle que l'écran « historique » la lira.
#[derive(Debug, Clone, Serialize, FromRow)]
pub struct JournalLigne {
    pub id: Uuid,
    pub objet: String,
    pub objet_ref: String,
    pub action: String,
    pub avant: Option<Value>,
    pub apres: Option<Value>,
    pub par: Option<Uuid>,
    pub le: DateTime<Utc>,
    /// Nom lisible de l'objet et de l'auteur du changement (l'écran n'affiche jamais un identifiant).
    pub libelle: Option<String>,
    pub par_nom: Option<String>,
}

impl PgEnt {
    /// Profil de l'établissement. `None` tant que personne ne l'a renseigné : **rien n'est créé**.
    pub async fn structure_profil(&self, a: &Acteur<'_>) -> Result<Option<Profil>, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielLire).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let p = lire_profil(&mut tx, a.etablissement_id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(p)
    }

    /// STR-01 / STR-03 : renseigne (ou remplace) le profil. Crée la ligne à la première saisie.
    pub async fn structure_profil_definir(
        &self,
        a: &Acteur<'_>,
        s: ProfilSaisie,
    ) -> Result<Profil, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        let v = valider_profil(&s)?;
        if let Some(j) = &s.jours_ouvres {
            if !jours_ouvres_valides(j) {
                return Err(invalide());
            }
        }
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let avant = lire_profil(&mut tx, a.etablissement_id, true).await?;
        if let (Some(att), Some(p)) = (s.version_attendue, &avant) {
            if att != p.version {
                return Err(conflit());
            }
        }
        sqlx::query(
            "INSERT INTO ent_etablissement_profil
                (etablissement_id, nom_officiel, nom_usage, logo_document_id, uai, secteur, contrat_type,
                 degres, types, academie_code, departement_code, zone_calendrier, regime_local,
                 tutelle_libelle, adresse, telephone, courriel_contact, modifie_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18)
             ON CONFLICT (etablissement_id) DO UPDATE SET
                nom_officiel = EXCLUDED.nom_officiel, nom_usage = EXCLUDED.nom_usage,
                logo_document_id = EXCLUDED.logo_document_id, uai = EXCLUDED.uai,
                secteur = EXCLUDED.secteur, contrat_type = EXCLUDED.contrat_type,
                degres = EXCLUDED.degres, types = EXCLUDED.types, academie_code = EXCLUDED.academie_code,
                departement_code = EXCLUDED.departement_code, zone_calendrier = EXCLUDED.zone_calendrier,
                regime_local = EXCLUDED.regime_local, tutelle_libelle = EXCLUDED.tutelle_libelle,
                adresse = EXCLUDED.adresse, telephone = EXCLUDED.telephone,
                courriel_contact = EXCLUDED.courriel_contact,
                version = ent_etablissement_profil.version + 1,
                modifie_par = EXCLUDED.modifie_par, modifie_le = now()",
        )
        .bind(a.etablissement_id)
        .bind(&v.nom_officiel)
        .bind(&v.nom_usage)
        .bind(s.logo_document_id)
        .bind(&v.uai)
        .bind(&v.secteur)
        .bind(&v.contrat_type)
        .bind(&v.degres)
        .bind(&v.types)
        .bind(&v.academie_code)
        .bind(&v.departement_code)
        .bind(&v.zone_calendrier)
        .bind(&v.regime_local)
        .bind(&v.tutelle_libelle)
        .bind(&v.adresse)
        .bind(&v.telephone)
        .bind(&v.courriel_contact)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Semaine type (D-036 : table typée) : remplacée si fournie, sinon posée par défaut à la création.
        match &s.jours_ouvres {
            Some(j) => ecrire_jours_ouvres(&mut tx, a.etablissement_id, j).await?,
            None => {
                let existe: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM ent_etablissement_jour_ouvre WHERE etablissement_id = $1)",
                )
                .bind(a.etablissement_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if !existe {
                    let defaut: Value =
                        sqlx::query_scalar("SELECT ent_etablissement_jours_ouvres($1)")
                            .bind(a.etablissement_id)
                            .fetch_one(&mut *tx)
                            .await
                            .map_err(db)?;
                    ecrire_jours_ouvres(&mut tx, a.etablissement_id, &defaut).await?;
                }
            }
        }
        let apres = lire_profil(&mut tx, a.etablissement_id, false)
            .await?
            .ok_or_else(introuvable)?;
        journaliser(
            &mut tx,
            a,
            "profil",
            &a.etablissement_id.to_string(),
            if avant.is_some() { "modifie" } else { "cree" },
            avant.as_ref().map(json_profil),
            Some(json_profil(&apres)),
        )
        .await?;
        // L'événement ne porte que la version : les consommateurs relisent le profil.
        let ev = publier(
            &mut tx,
            a,
            "referentiel.profil_modifie",
            a.etablissement_id,
            json!({ "version": apres.version }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(apres)
    }

    /// STR-03 : règle le fuseau horaire IANA de l'établissement. Changer de fuseau pendant une
    /// année courante déplace les bords de journée : refus tant que l'appelant ne le confirme pas.
    pub async fn structure_fuseau_definir(
        &self,
        a: &Acteur<'_>,
        fuseau: &str,
        confirmer_en_cours_annee: bool,
    ) -> Result<String, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        let fuseau = requis(fuseau, 64)?;
        // PostgreSQL est la référence des noms IANA : un nom inconnu lève une erreur.
        sqlx::query("SELECT timezone($1, TIMESTAMPTZ '2000-01-01 00:00:00+00')")
            .bind(&fuseau)
            .fetch_one(&mut *TenantTx::begin(self.pool(), a.etablissement_id).await?)
            .await
            .map_err(|_| invalide())?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let actuel = structure::fuseau(&mut tx, a.etablissement_id).await?;
        if actuel == fuseau {
            tx.commit().await.map_err(db)?;
            return Ok(fuseau);
        }
        let en_cours: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante)",
        )
        .bind(a.etablissement_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if en_cours && !confirmer_en_cours_annee {
            return Err(conflit());
        }
        sqlx::query(
            "INSERT INTO ent_etablissement_parametre (etablissement_id, fuseau, updated_by)
             VALUES ($1,$2,$3)
             ON CONFLICT (etablissement_id) DO UPDATE SET fuseau = EXCLUDED.fuseau,
                    updated_by = EXCLUDED.updated_by, updated_at = now()",
        )
        .bind(a.etablissement_id)
        .bind(&fuseau)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            a,
            "fuseau",
            &a.etablissement_id.to_string(),
            "modifie",
            Some(json!({ "fuseau": actuel })),
            Some(json!({ "fuseau": fuseau, "annee_en_cours": en_cours })),
        )
        .await?;
        let ev = publier(
            &mut tx,
            a,
            "referentiel.profil_modifie",
            a.etablissement_id,
            json!({ "fuseau": fuseau }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(fuseau)
    }

    /// Historique de structure d'un objet (profil, paramètre, site, salle…), plus récent d'abord.
    pub async fn structure_journal(
        &self,
        a: &Acteur<'_>,
        objet: &str,
        objet_ref: Option<&str>,
        limite: i64,
    ) -> Result<Vec<JournalLigne>, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielLire).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let rows = sqlx::query_as::<_, JournalLigne>(
            "SELECT j.id, j.objet, j.objet_ref, j.action, j.avant, j.apres, j.par, j.le,
                    COALESCE(j.apres->>'libelle', j.apres->>'nom', j.avant->>'libelle', j.avant->>'nom', j.apres->>'code',
                             CASE j.objet
                               WHEN 'periodisation' THEN (SELECT x.libelle FROM ent_periodisation x WHERE x.etablissement_id = $1 AND x.id::text = j.objet_ref)
                               WHEN 'periode' THEN (SELECT x.libelle FROM ent_periode x WHERE x.etablissement_id = $1 AND x.id::text = j.objet_ref)
                               WHEN 'matiere' THEN (SELECT x.libelle FROM ent_matiere x WHERE x.etablissement_id = $1 AND x.id::text = j.objet_ref)
                               WHEN 'groupe' THEN (SELECT x.libelle FROM ent_groupe x WHERE x.etablissement_id = $1 AND x.id::text = j.objet_ref)
                               WHEN 'cours' THEN (SELECT x.libelle FROM ent_cours x WHERE x.etablissement_id = $1 AND x.id::text = j.objet_ref)
                               WHEN 'salle' THEN (SELECT x.libelle FROM ent_salle x WHERE x.etablissement_id = $1 AND x.id::text = j.objet_ref)
                             END) AS libelle,
                    (SELECT u.display_name FROM ent_user u WHERE u.id = j.par) AS par_nom
               FROM ent_structure_journal j
              WHERE j.etablissement_id = $1 AND j.objet = $2 AND ($3::text IS NULL OR j.objet_ref = $3)
              ORDER BY j.le DESC, j.id LIMIT $4",
        )
        .bind(a.etablissement_id)
        .bind(objet)
        .bind(objet_ref)
        .bind(limite.clamp(1, 500))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows)
    }
}

// ───────────────────────── Paramètres (STR-10) ─────────────────────────

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TypeParam {
    Entier,
    Booleen,
    Heure,
}

/// Définition d'une clé connue : type, bornes, défaut, socle propriétaire.
#[derive(Debug, Clone, Serialize)]
pub struct DefinitionParam {
    pub cle: &'static str,
    pub libelle: &'static str,
    pub type_param: TypeParam,
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub defaut: Value,
    pub socle_proprietaire: i16,
}

/// Registre des clés connues. **Toute clé absente d'ici est refusée** (clé inconnue = erreur).
/// Les autres socles y ajoutent leurs clés avec leur numéro de socle.
pub fn registre() -> Vec<DefinitionParam> {
    vec![
        DefinitionParam {
            cle: "structure.duree_seance_defaut_min",
            libelle: "Durée par défaut d'une séance (minutes)",
            type_param: TypeParam::Entier,
            min: Some(15),
            max: Some(240),
            defaut: json!(55),
            socle_proprietaire: 5,
        },
        entier("sorties.delai_anticipee_minutes", "Sortie anticipée : délai minimal (minutes) entre l'annulation et la sortie pour prévenir la famille", 0, 1440, 60, 14),
        entier("accueil.recherche_escalade_minutes", "Élève introuvable : prévenir la direction si la recherche reste ouverte (minutes, 0 = jamais)", 0, 240, 15, 14),
        DefinitionParam {
            cle: "accueil.alerte_soir_heure",
            libelle: "Accueil : heure de l'alerte sur les visiteurs non sortis",
            type_param: TypeParam::Heure,
            min: None,
            max: None,
            defaut: json!("18:00"),
            socle_proprietaire: 14,
        },
        DefinitionParam {
            cle: "sorties.retour_midi_heure",
            libelle: "Sorties : heure à laquelle un élève sorti à midi doit être revenu",
            type_param: TypeParam::Heure,
            min: None,
            max: None,
            defaut: json!("14:00"),
            socle_proprietaire: 14,
        },
        DefinitionParam {
            cle: "structure.demi_journee_coupure",
            libelle: "Heure qui sépare le matin de l'après-midi",
            type_param: TypeParam::Heure,
            min: None,
            max: None,
            defaut: json!("12:30"),
            socle_proprietaire: 5,
        },
        DefinitionParam {
            cle: "structure.trajet_defaut_min",
            libelle: "Temps de trajet par défaut vers un lieu extérieur (minutes)",
            type_param: TypeParam::Entier,
            min: Some(0),
            max: Some(120),
            defaut: json!(0),
            socle_proprietaire: 5,
        },
        DefinitionParam {
            cle: "appel.confirmation_avance_min",
            libelle: "Appel fait en avance : aucune confirmation demandée jusqu'à ce nombre de minutes avant le début du cours",
            type_param: TypeParam::Entier,
            min: Some(0),
            max: Some(720),
            defaut: json!(15),
            socle_proprietaire: 12,
        },
        DefinitionParam {
            cle: "sorties.midi_debut",
            libelle: "Heure à partir de laquelle une sortie « midi » commence",
            type_param: TypeParam::Heure,
            min: None,
            max: None,
            defaut: json!("12:00"),
            socle_proprietaire: 12,
        },
        DefinitionParam {
            cle: "sorties.apres_midi_debut",
            libelle: "Heure à partir de laquelle une sortie « après-midi » commence",
            type_param: TypeParam::Heure,
            min: None,
            max: None,
            defaut: json!("14:00"),
            socle_proprietaire: 12,
        },
        DefinitionParam {
            cle: "sorties.soir_debut",
            libelle: "Heure à partir de laquelle une sortie « soir » commence",
            type_param: TypeParam::Heure,
            min: None,
            max: None,
            defaut: json!("15:00"),
            socle_proprietaire: 12,
        },
        DefinitionParam {
            cle: "sorties.autorisation_annuelle",
            libelle: "Les autorisations de sortie se reconfirment à chaque année scolaire",
            type_param: TypeParam::Booleen,
            min: None,
            max: None,
            defaut: json!(true),
            socle_proprietaire: 12,
        },
        booleen(
            "suivi.parler_psy",
            "« Parler à quelqu'un » : les élèves peuvent s'adresser au psychologue",
            true,
            36,
        ),
        booleen(
            "suivi.parler_social",
            "« Parler à quelqu'un » : les élèves peuvent s'adresser à l'assistant social",
            true,
            36,
        ),
        booleen(
            "suivi.parler_infirmerie",
            "« Parler à quelqu'un » : les élèves peuvent s'adresser à l'infirmerie",
            true,
            36,
        ),
        booleen(
            "suivi.parler_cpe",
            "« Parler à quelqu'un » : les élèves peuvent s'adresser à la vie scolaire (CPE)",
            true,
            36,
        ),
        booleen(
            "suivi.parler_adulte_confiance",
            "« Parler à quelqu'un » : les élèves peuvent s'adresser à un adulte de confiance",
            true,
            36,
        ),
        booleen(
            "sorties.sans_choix_suit_regle",
            "Au portail, sans réponse de la famille, la règle de sortie du niveau et du régime s'applique (sinon : refus)",
            false,
            12,
        ),
        booleen(
            "sorties.majeur_libre",
            "Au portail, un élève majeur sort librement (sauf interdiction posée par l'établissement)",
            false,
            12,
        ),
        DefinitionParam {
            cle: "dispense.dispense_de_venir_a_partir_de_jours",
            libelle: "Une dispense d'au moins tant de jours propose « dispensé de venir » (0 : jamais)",
            type_param: TypeParam::Entier,
            min: Some(0),
            max: Some(365),
            defaut: json!(0),
            socle_proprietaire: 12,
        },
        DefinitionParam {
            cle: "edt.heure_message_veille",
            libelle: "Heure du message de la veille (changements d'emploi du temps du lendemain matin)",
            type_param: TypeParam::Heure,
            min: None,
            max: None,
            defaut: json!("18:30"),
            socle_proprietaire: 10,
        },
        DefinitionParam {
            cle: "edt.publication_deux_temps",
            libelle: "Publier un emploi du temps en deux temps (personnels d'abord, familles et élèves ensuite)",
            type_param: TypeParam::Booleen,
            min: None,
            max: None,
            defaut: json!(true),
            socle_proprietaire: 10,
        },
        DefinitionParam {
            cle: "edt.publication_delai_jours_ouvres",
            libelle: "Délai (jours ouvrés) entre la publication aux personnels et la diffusion aux familles",
            type_param: TypeParam::Entier,
            min: Some(0),
            max: Some(15),
            defaut: json!(2),
            socle_proprietaire: 10,
        },
        DefinitionParam {
            cle: "voyages.aide_seuil_seconde_validation_centimes",
            libelle: "Aide ou report de voyage au-dessus duquel une seconde personne valide (en euros)",
            type_param: TypeParam::Entier,
            min: Some(0),
            max: Some(10_000_000),
            defaut: json!(15_000),
            socle_proprietaire: 42,
        },
        DefinitionParam {
            cle: "voyages.aide_fonds_social_seconde_validation",
            libelle: "Toute aide de voyage du fonds social exige la validation d'une seconde personne",
            type_param: TypeParam::Booleen,
            min: None,
            max: None,
            defaut: json!(true),
            socle_proprietaire: 42,
        },
        DefinitionParam {
            cle: "voyages.relances_familles_automatiques",
            libelle: "Les familles sont relancées automatiquement (J-21, J-10, J-5) pour les autorisations de sortie manquantes",
            type_param: TypeParam::Booleen,
            min: None,
            max: None,
            defaut: json!(true),
            socle_proprietaire: 42,
        },
        DefinitionParam {
            cle: "structure.salles_reservables_par_defaut",
            libelle: "Une salle nouvellement créée est réservable",
            type_param: TypeParam::Booleen,
            min: None,
            max: None,
            // D-058 : toutes les salles sont réservables, sauf choix contraire.
            defaut: json!(true),
            socle_proprietaire: 5,
        },
        DefinitionParam {
            cle: "salles.reserver_pour_collegue_ouvert",
            libelle: "Tout le personnel peut réserver une salle pour un collègue (sinon les seuls gestionnaires)",
            type_param: TypeParam::Booleen,
            min: None,
            max: None,
            // Comme l'application d'origine : réservé aux gestionnaires, sauf choix de l'établissement.
            defaut: json!(false),
            socle_proprietaire: 19,
        },
        DefinitionParam {
            cle: "salles.confirmation_demandeur",
            libelle: "La personne qui réserve, déplace ou annule reçoit une confirmation",
            type_param: TypeParam::Booleen,
            min: None,
            max: None,
            defaut: json!(true),
            socle_proprietaire: 19,
        },
        DefinitionParam {
            cle: "salles.horizon_jours",
            libelle: "Jusqu'à combien de jours à l'avance on réserve une salle sans réglage propre (gestionnaires exemptés)",
            type_param: TypeParam::Entier,
            min: Some(1),
            max: Some(400),
            defaut: json!(56),
            socle_proprietaire: 19,
        },
        DefinitionParam {
            cle: "salles.heure_debut_journee",
            libelle: "Début de la première ligne du planning des salles quand aucune grille horaire n'est saisie",
            type_param: TypeParam::Heure,
            min: None,
            max: None,
            defaut: json!("08:30"),
            socle_proprietaire: 19,
        },
        DefinitionParam {
            cle: "salles.planning_montre_professeur",
            libelle: "Le planning des salles nomme le professeur du cours (sinon matière et classe seules)",
            type_param: TypeParam::Booleen,
            min: None,
            max: None,
            defaut: json!(true),
            socle_proprietaire: 19,
        },
        booleen("suivi.avis_danger_immediat", "En cas de danger immédiat signalé, envoyer à la cellule de protection un avis sans aucun détail", true, 36),
        booleen("repas.annulation_eleve_majeur", "Un élève majeur peut lui-même annuler ou remettre son repas", true, 40),
        booleen("repas.annulation_eleve_mineur", "Un élève mineur peut lui-même annuler ou remettre son repas", false, 40),
        entier("publications.seuil_validation", "Seconde validation d'une publication au-delà de ce nombre de destinataires (0 : seulement pour tout l'établissement)", 0, 2000, 200, 17),
        booleen("publications.direction_dispensee", "La direction publie sans seconde validation, après avoir vu l'aperçu", false, 17),
        entier("publications.epingles_max", "Publications épinglées au plus pour un même destinataire", 1, 5, 2, 17),
        entier("publications.epingle_jours_max", "Durée maximale d'une épingle, en jours", 7, 30, 30, 17),
        entier("publications.budget_attention", "Avis de publications par personne sur 7 jours au-delà desquels une publication ordinaire n'envoie plus d'avis (0 : sans limite)", 0, 20, 4, 17),
        booleen("publications.ecran_menus", "L'écran du hall montre les menus du jour", true, 17),
        booleen("publications.ecran_cours", "L'écran du hall montre les cours annulés du jour (classe, matière, heure, sans nom de personnel)", true, 17),
        booleen("publications.avis_groupe_soir", "Les avis des publications ordinaires partent groupés le soir", true, 17),
        DefinitionParam {
            cle: "publications.avis_soir_heure",
            libelle: "Heure de l'avis groupé du soir",
            type_param: TypeParam::Heure,
            min: None,
            max: None,
            defaut: json!("18:00"),
            socle_proprietaire: 17,
        },
        booleen("publications.resume_actif", "Envoyer chaque semaine le résumé des publications non lues", true, 17),
        entier("publications.resume_jour", "Jour du résumé hebdomadaire (1 lundi … 7 dimanche)", 1, 7, 5, 17),
        DefinitionParam {
            cle: "publications.resume_heure",
            libelle: "Heure du résumé hebdomadaire",
            type_param: TypeParam::Heure,
            min: None,
            max: None,
            defaut: json!("17:00"),
            socle_proprietaire: 17,
        },
        entier("discipline.preavis_retenue_jours", "Jours ouvrés de préavis aux familles avant une retenue", 0, 10, 2, 13),
        booleen("discipline.eleve_voit_punitions", "L'élève voit ses punitions et retenues (sinon, seuls ses représentants légaux)", false, 13),
        booleen("discipline.eleve_voit_suivi", "L'élève voit son suivi éducatif (sinon, seuls ses représentants légaux)", false, 13),
        entier("echanges.seuil_volume_pct", "Imports : bloquer un fichier qui change ou retire plus de ce pourcentage d'élèves", 5, 50, 20, 9),
        entier("echanges.effectif_min_garde_fou", "Imports : ce blocage s'applique à partir de ce nombre d'élèves", 5, 500, 20, 9),
        entier("echanges.alerte_attente_jours", "Imports : jours d'attente d'un fichier déposé avant alerte au tableau de bord", 1, 90, 7, 9),
        booleen("paiements.recours_cosignataire", "Proposer un recours contre un co-signataire solidaire quand un payeur ne paie pas sa part après mise en demeure (la direction décide ; rien n'est envoyé seul)", false, 25),
        booleen("inscriptions.messages_tous_responsables", "Messages d'inscription (décision, report de date, relance de pièces) envoyés à tous les titulaires de l'autorité parentale, et non au seul premier responsable", true, 3),
        entier("inscriptions.invitation_jours", "Durée de validité (jours) d'une invitation aux familles", 3, 60, 14, 3),
        entier("inscriptions.accord_jours", "Durée (jours) laissée au second responsable pour donner son accord", 7, 45, 15, 3),
        entier("inscriptions.purge_non_aboutis_jours", "Jours avant destruction des pièces d'un dossier non abouti (puis effacement des données du candidat, sur aperçu)", 60, 730, 180, 3),
        entier("dossier.echange_garde_jours_max", "Durée maximale (jours) d'un échange ponctuel de résidence", 1, 62, 14, 2),
        entier("personnels.invitation_jours", "Durée de validité (jours) du lien d'invitation d'un personnel envoyé par courriel", 1, 30, 7, 6),
        booleen("personnels.equipe_familles", "Les familles et les élèves voient l'équipe de l'élève (enseignants et responsables)", true, 6),
        entier("rendezvous.annulation_famille_heures", "Heures avant un rendez-vous en deçà desquelles une famille ne peut plus l'annuler en ligne", 0, 72, 2, 19),
        entier("rendezvous.rappel_heures", "Rappel envoyé avant un rendez-vous, en heures (0 : aucun rappel)", 0, 72, 24, 19),
        entier("rendezvous.choix_heures", "Heures avant un créneau proposé en deçà desquelles il ne peut plus être choisi", 0, 72, 1, 19),
        entier("rendezvous.demandes_par_personne", "Demandes de rendez-vous en attente qu'une famille peut avoir auprès d'une même personne (trois fois plus au total)", 1, 10, 2, 19),
        entier("rencontres.reservation_heures", "Rencontres : heures avant un créneau en deçà desquelles une famille ne peut plus le réserver", 0, 72, 12, 19),
        entier("retards.avis_minutes_min", "Ne prévenir la famille d'un retard qu'à partir de ce nombre de minutes (0 : tous les retards)", 0, 60, 0, 12),
        booleen("evaluations.avis_note", "Prévenir les familles et les élèves à chaque évaluation publiée", true, 15),
        booleen("evaluations.demandes_revision", "Les familles et les élèves peuvent demander en ligne la révision d'une note", true, 15),
        booleen("evaluations.demandes_explication", "Les familles et les élèves peuvent demander en ligne une explication sur un bulletin", true, 15),
        booleen("restauration.rappel_reservation", "Rappeler aux familles de réserver les repas de la semaine suivante", true, 40),
        entier("restauration.rappel_reservation_jour", "Jour du rappel de réservation (1 lundi … 5 vendredi)", 1, 5, 4, 40),
        entier("cdi.reservation_horizon_jours", "CDI : jusqu'à combien de jours à l'avance un élève réserve sa place", 1, 60, 14, 25),
        entier("cdi.rappel_depart_jours", "CDI : signaler les prêts non rendus d'un élève qui part dans moins de (jours)", 7, 90, 30, 25),
        entier("finances.information_echeance_jours", "Prévenir le payeur avant l'échéance d'une facture non prélevée (jours avant)", 1, 15, 3, 44),
        entier("pilotage.resume_jour", "Jour du résumé de pilotage (1 lundi … 7 dimanche)", 1, 7, 1, 47),
        entier("comptabilite.piece_manquante_jours", "Comptabilité : signaler une pièce des finances restée sans écriture après (jours)", 3, 30, 7, 45),
        entier("notifications.sms_reserve_urgences_pct", "SMS : part du plafond du jour gardée pour ce qui ne peut pas attendre (absence, alerte, danger), en %", 0, 50, 20, 8),
        booleen("messagerie.boites_fermees_vacances", "Messagerie : les boîtes des services qui ont des horaires sont fermées les jours fériés, de fermeture et de vacances", true, 16),
        booleen("discipline.seances_retenue_auto", "Créer seules les séances de retenue des huit prochaines semaines à partir des créneaux habituels (hors vacances et jours fériés)", true, 13),
        booleen("personnels.depart_auto", "Le lendemain d'un départ planifié, appliquer seul la fin de l'engagement, des missions et de l'accès (sauf blocage)", true, 14),
        booleen("notifications.alerte_budget_sms", "Prévenir la direction quand 80 % du plafond de SMS du jour est atteint", true, 8),
        booleen("notifications.silence_absents", "Personnel en absence validée : ni SMS ni notification mobile, les e-mails attendent le retour (les urgences passent)", true, 15),
        booleen("notifications.sms_repli", "Qui n'a choisi que le SMS reçoit un avis neutre pour un cours annulé, une convocation ou une signature", true, 8),
        booleen("documents.rappel_signature", "Rappeler aux signataires un document à signer, sept jours avant l'échéance", true, 30),
        booleen("publications.rappel_auteur_lecture", "Prévenir l'auteur d'une publication deux jours avant puis le lendemain de l'échéance, s'il reste des non-lecteurs", true, 17),
        booleen("examens.recalcul_candidats_auto", "Mettre à jour seul les candidats des épreuves à venir (arrivées, départs, changements de classe)", true, 22),
        booleen("eleves.tache_majorite", "Avant les 18 ans d'un élève, prévenir le secrétariat des points à revoir", true, 5),
        booleen("bourses.versements_auto", "Prévoir seul les trois versements d'une bourse versée à la famille, dès l'accord", true, 35),
        booleen("orientation.sans_solution_auto", "À partir de la date de contrôle, tenir seule la liste des élèves sans solution", true, 38),
        booleen("paie.preparation_auto", "Ouvrir le mois de paie et reprendre seul les heures et absences validées, tant qu'il n'est pas arrêté", true, 49),
        booleen("edt.rappel_matin", "Rappeler le matin même un changement de cours annoncé la veille au soir", true, 10),
        DefinitionParam {
            cle: "edt.heure_rappel_matin",
            libelle: "Heure de ce rappel du matin (entre 05:00 et 09:00)",
            type_param: TypeParam::Heure,
            min: None,
            max: None,
            defaut: json!("06:30"),
            socle_proprietaire: 10,
        },
        booleen("edt.familles_motif_absence", "Dire aux familles et aux élèves qu'un cours est annulé pour absence du professeur (sinon : annulé, sans raison)", true, 10),
        booleen("accueil.avis_sortie", "Prévenir les responsables quand un élève quitte l'établissement avant la fin de la journée avec une personne autorisée", true, 14),
        booleen("inscriptions.message_bienvenue", "Message de bienvenue aux responsables quand une première inscription est validée", true, 3),
        booleen("inscriptions.message_reinscription", "Prévenir les responsables quand une réinscription est validée", true, 3),
        entier("evaluations.cloture_appreciations_jours", "Fermer automatiquement les appréciations ce nombre de jours avant le conseil de classe (0 : fermeture à la main)", 0, 7, 1, 15),
        booleen("evaluations.rappels_professeurs", "Rappeler aux professeurs, 7 et 2 jours avant l'arrêt des notes, ce qu'il leur reste à saisir", true, 15),
        entier("assiduite.arret_mois_jour", "Jour du mois à partir duquel les absences du mois précédent sont arrêtées", 1, 15, 1, 12),
        booleen("messagerie.familles_vers_pp", "Les familles peuvent écrire au professeur principal de leur enfant", true, 12),
        booleen("absences.avis_meme_excusee", "Envoyer quand même à la famille l'avis d'absence pas encore parti quand la vie scolaire a déjà excusé l'absence", false, 12),
        booleen("absences.pp_voit_jour", "Le professeur principal voit les absences du jour de sa classe sur la page de la classe", true, 12),
        booleen("absences.professeur_lit_motif", "Les professeurs lisent le motif d'absence écrit par la famille (sinon, seulement qu'un motif a été transmis)", false, 12),
        booleen("signatures.papier_chef_par_secretariat", "Le secrétariat peut enregistrer la signature papier du chef d'établissement (scan obligatoire, chef prévenu)", true, 35),
        entier("afaire.justifier_absence_jours", "Jours laissés aux familles pour justifier une absence", 1, 30, 3, 9),
        entier("afaire.signer_carnet_jours", "Jours laissés aux familles pour signer un mot du carnet", 1, 30, 7, 9),
        DefinitionParam {
            cle: "notifications.calme_debut",
            libelle: "Heures calmes des alertes (e-mail, SMS, mobile) : début (même heure que la fin : pas d'heures calmes)",
            type_param: TypeParam::Heure,
            min: None,
            max: None,
            defaut: json!("20:30"),
            socle_proprietaire: 8,
        },
        DefinitionParam {
            cle: "notifications.calme_fin",
            libelle: "Heures calmes des alertes : fin",
            type_param: TypeParam::Heure,
            min: None,
            max: None,
            defaut: json!("07:00"),
            socle_proprietaire: 8,
        },
        booleen("notifications.calme_dimanche", "Heures calmes des alertes : tout le dimanche", true, 8),
        booleen("notifications.calme_samedi", "Heures calmes des alertes : tout le samedi", false, 8),
        booleen("notifications.calme_tous_avis", "Heures calmes des alertes : aussi pour les autres envois (les urgences partent toujours)", false, 8),
        booleen("notifications.sms_alertes", "Autoriser le SMS pour les avis importants (absence, santé) aux personnes qui l'acceptent", false, 8),
        entier("formulaires.seuil_validation", "Formulaires : nombre d'élèves au-delà duquel la publication attend une seconde personne", 1, 5000, 200, 18),
        booleen("conseils.pp_fixe_decision", "Le professeur principal enregistre lui-même la décision du conseil (passage, redoublement, orientation) ; sinon la direction seule", true, 15),
        booleen("conseils.mention_felicitations", "Mention du conseil proposée : Félicitations", true, 15),
        booleen("conseils.mention_complement", "Mention du conseil proposée : Compliments", true, 15),
        booleen("conseils.mention_encouragements", "Mention du conseil proposée : Encouragements", true, 15),
        booleen("conseils.mention_mise_en_garde_travail", "Mention du conseil proposée : Mise en garde (travail)", true, 15),
        booleen("conseils.mention_mise_en_garde_conduite", "Mention du conseil proposée : Mise en garde (conduite)", true, 15),
        booleen("voyages.rappels_organisateur_auto", "Voyages : rappeler automatiquement à l'organisateur ce qui reste à faire avant le départ", true, 42),
        booleen("anniversaires.eleves", "Anniversaires des élèves affichés au personnel", true, 6),
        booleen("anniversaires.personnel", "Anniversaires du personnel affichés aux collègues", true, 6),
        booleen(
            "anniversaires.eleves_tout_le_personnel",
            "Anniversaires des élèves : visibles de tout le personnel (et non des seuls élèves suivis)",
            false,
            6,
        ),
        entier("masques.colonnes", "Masques téléphones : colonnes d'encoches", 2, 12, 4, 7),
        entier("masques.rangees", "Masques téléphones : rangées d'encoches", 1, 40, 12, 7),
        entier("masques.encoche_largeur", "Masques téléphones : largeur d'une encoche (mm)", 40, 180, 80, 7),
        entier("masques.encoche_hauteur", "Masques téléphones : hauteur d'une encoche (mm)", 5, 40, 10, 7),
        entier("masques.ecart_horizontal", "Masques téléphones : écart entre colonnes (mm)", 2, 40, 8, 7),
        entier("masques.ecart_vertical", "Masques téléphones : écart entre rangées (mm)", 6, 40, 10, 7),
        entier("masques.bloc_largeur", "Masques téléphones : largeur du bac (mm)", 100, 400, 360, 7),
        entier("masques.bloc_hauteur", "Masques téléphones : hauteur du bac (mm)", 100, 263, 260, 7),
        booleen("voyages.copie_identite_conservee", "Voyages à l'étranger : autoriser un agent à conserver une copie d'une pièce d'identité (sinon, la pièce est seulement vue et notée) ; la copie est détruite un mois après le retour", false, 42),
    ]
}

fn entier(
    cle: &'static str,
    libelle: &'static str,
    min: i64,
    max: i64,
    defaut: i64,
    socle_proprietaire: i16,
) -> DefinitionParam {
    DefinitionParam {
        cle,
        libelle,
        type_param: TypeParam::Entier,
        min: Some(min),
        max: Some(max),
        defaut: json!(defaut),
        socle_proprietaire,
    }
}

fn booleen(
    cle: &'static str,
    libelle: &'static str,
    defaut: bool,
    socle_proprietaire: i16,
) -> DefinitionParam {
    DefinitionParam {
        cle,
        libelle,
        type_param: TypeParam::Booleen,
        min: None,
        max: None,
        defaut: json!(defaut),
        socle_proprietaire,
    }
}

/// Nom du type en base (`ent_parametre.type_param`, D-036).
fn nom_type(t: TypeParam) -> &'static str {
    match t {
        TypeParam::Entier => "entier",
        TypeParam::Booleen => "booleen",
        TypeParam::Heure => "heure",
    }
}

/// Valeur d'échange (déjà validée par [`valider_valeur`]) → colonnes typées : (entier, booléen, heure).
fn valeur_typee(v: &Value) -> (Option<i64>, Option<bool>, Option<String>) {
    (v.as_i64(), v.as_bool(), v.as_str().map(str::to_string))
}

pub(crate) fn definition(cle: &str) -> Option<DefinitionParam> {
    registre().into_iter().find(|d| d.cle == cle)
}

fn valider_valeur(def: &DefinitionParam, v: &Value) -> Result<(), EntDbError> {
    let ok = match def.type_param {
        TypeParam::Entier => v
            .as_i64()
            .is_some_and(|n| def.min.is_none_or(|m| n >= m) && def.max.is_none_or(|m| n <= m)),
        TypeParam::Booleen => v.is_boolean(),
        TypeParam::Heure => v
            .as_str()
            .is_some_and(|s| chrono::NaiveTime::parse_from_str(s, "%H:%M").is_ok()),
    };
    if ok {
        Ok(())
    } else {
        Err(invalide())
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ParametreVue {
    #[serde(flatten)]
    pub definition: DefinitionParam,
    /// Valeur effective (défaut si jamais modifié).
    pub valeur: Value,
    pub personnalise: bool,
    pub version: i32,
    pub modifie_par: Option<Uuid>,
    pub modifie_le: Option<DateTime<Utc>>,
}

impl PgEnt {
    /// Tous les paramètres connus avec leur valeur effective. N'écrit rien.
    pub async fn structure_parametres(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<ParametreVue>, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielLire).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        type Ligne = (String, Value, i32, Option<Uuid>, DateTime<Utc>);
        let lignes: Vec<Ligne> = sqlx::query_as(
            "SELECT cle, ent_parametre_valeur_json(p), version, modifie_par, modifie_le FROM ent_parametre p
              WHERE etablissement_id = $1 AND type_param IS NOT NULL",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(registre()
            .into_iter()
            .map(|d| match lignes.iter().find(|l| l.0 == d.cle) {
                Some((_, v, ver, par, le)) => ParametreVue {
                    valeur: v.clone(),
                    personnalise: true,
                    version: *ver,
                    modifie_par: *par,
                    modifie_le: Some(*le),
                    definition: d,
                },
                None => ParametreVue {
                    valeur: d.defaut.clone(),
                    personnalise: false,
                    version: 0,
                    modifie_par: None,
                    modifie_le: None,
                    definition: d,
                },
            })
            .collect())
    }

    /// STR-10 : modifie un paramètre. Clé connue, valeur validée, version incrémentée, journal.
    /// `version_attendue` (0 = jamais modifié) protège d'une modification concurrente.
    pub async fn structure_parametre_definir(
        &self,
        a: &Acteur<'_>,
        cle: &str,
        valeur: Value,
        version_attendue: Option<i32>,
    ) -> Result<ParametreVue, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        let def = definition(cle).ok_or_else(invalide)?;
        valider_valeur(&def, &valeur)?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let avant: Option<(Value, i32)> = sqlx::query_as(
            "SELECT ent_parametre_valeur_json(p), version FROM ent_parametre p
              WHERE etablissement_id = $1 AND cle = $2 AND type_param IS NOT NULL FOR UPDATE",
        )
        .bind(a.etablissement_id)
        .bind(cle)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let version_actuelle = avant.as_ref().map_or(0, |x| x.1);
        if version_attendue.is_some_and(|v| v != version_actuelle) {
            return Err(conflit());
        }
        let (v_entier, v_booleen, v_heure) = valeur_typee(&valeur);
        let (version, modifie_le): (i32, DateTime<Utc>) = sqlx::query_as(
            "INSERT INTO ent_parametre (etablissement_id, cle, type_param, valeur_entier, valeur_booleen,
                    valeur_heure, version, socle_proprietaire, modifie_par)
             VALUES ($1,$2,$3,$6,$7,$8::text::time,1,$4,$5)
             ON CONFLICT (etablissement_id, cle) DO UPDATE SET type_param = EXCLUDED.type_param,
                    valeur_entier = EXCLUDED.valeur_entier, valeur_booleen = EXCLUDED.valeur_booleen,
                    valeur_heure = EXCLUDED.valeur_heure,
                    version = ent_parametre.version + 1, modifie_par = EXCLUDED.modifie_par, modifie_le = now()
             RETURNING version, modifie_le",
        )
        .bind(a.etablissement_id)
        .bind(cle)
        .bind(nom_type(def.type_param))
        .bind(def.socle_proprietaire)
        .bind(a.user_id)
        .bind(v_entier)
        .bind(v_booleen)
        .bind(v_heure)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            a,
            "parametre",
            cle,
            if avant.is_some() { "modifie" } else { "cree" },
            avant.map(|x| json!({ "valeur": x.0, "version": x.1 })),
            Some(json!({ "valeur": valeur, "version": version })),
        )
        .await?;
        let ev = publier(
            &mut tx,
            a,
            "referentiel.parametre_modifie",
            a.etablissement_id,
            json!({ "cle": cle, "version": version }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(ParametreVue {
            valeur,
            personnalise: true,
            version,
            modifie_par: Some(a.user_id),
            modifie_le: Some(modifie_le),
            definition: def,
        })
    }
}

// ───────────────────────── Préréglages (STR-02) ─────────────────────────

/// Préréglage proposé au départ : une COPIE modifiable, jamais un lien.
#[derive(Debug, Clone, Serialize)]
pub struct Prereglage {
    pub code: &'static str,
    pub libelle: &'static str,
    pub secteur: &'static str,
    pub degres: Vec<&'static str>,
    pub types: Vec<&'static str>,
    pub jours_ouvres: Value,
    pub parametres: Vec<(&'static str, Value)>,
}

fn semaine(mercredi_matin_seulement: bool, samedi_matin: bool) -> Value {
    let plein = json!(["matin", "apres_midi"]);
    let mut o = serde_json::Map::new();
    o.insert("lun".into(), plein.clone());
    o.insert("mar".into(), plein.clone());
    o.insert(
        "mer".into(),
        if mercredi_matin_seulement {
            json!(["matin"])
        } else {
            plein.clone()
        },
    );
    o.insert("jeu".into(), plein.clone());
    o.insert("ven".into(), plein);
    if samedi_matin {
        o.insert("sam".into(), json!(["matin"]));
    }
    Value::Object(o)
}

pub fn prereglages() -> Vec<Prereglage> {
    vec![
        Prereglage {
            code: "college_public",
            libelle: "Collège public",
            secteur: "public",
            degres: vec!["second"],
            types: vec!["college"],
            jours_ouvres: semaine(true, false),
            parametres: vec![("structure.duree_seance_defaut_min", json!(55))],
        },
        Prereglage {
            code: "lycee_general_public",
            libelle: "Lycée général et technologique public",
            secteur: "public",
            degres: vec!["second"],
            types: vec!["lycee_gt"],
            jours_ouvres: semaine(false, false),
            parametres: vec![("structure.duree_seance_defaut_min", json!(55))],
        },
        Prereglage {
            code: "lycee_professionnel_public",
            libelle: "Lycée professionnel public",
            secteur: "public",
            degres: vec!["second"],
            types: vec!["lycee_pro"],
            jours_ouvres: semaine(false, false),
            parametres: vec![("structure.duree_seance_defaut_min", json!(55))],
        },
        Prereglage {
            code: "ecole_publique",
            libelle: "École publique",
            secteur: "public",
            degres: vec!["premier"],
            types: vec!["ecole"],
            jours_ouvres: json!({
                "lun": ["matin", "apres_midi"], "mar": ["matin", "apres_midi"],
                "jeu": ["matin", "apres_midi"], "ven": ["matin", "apres_midi"]
            }),
            parametres: vec![("structure.duree_seance_defaut_min", json!(45))],
        },
        Prereglage {
            code: "etablissement_prive_sous_contrat",
            libelle: "Établissement privé sous contrat (collège et lycée)",
            secteur: "prive_sous_contrat",
            degres: vec!["second"],
            types: vec!["college", "lycee_gt"],
            jours_ouvres: semaine(true, true),
            parametres: vec![("structure.duree_seance_defaut_min", json!(55))],
        },
        Prereglage {
            code: "etablissement_hors_contrat",
            libelle: "Établissement privé hors contrat",
            secteur: "prive_hors_contrat",
            degres: vec!["second"],
            types: vec![],
            jours_ouvres: semaine(false, false),
            parametres: vec![("structure.duree_seance_defaut_min", json!(55))],
        },
    ]
}

/// Ce que l'application d'un préréglage changerait (aperçu) ou a changé.
#[derive(Debug, Clone, Serialize)]
pub struct ApercuPrereglage {
    pub code: String,
    pub applique: bool,
    pub champs: Value,
    /// Paramètres qui seront posés (ceux déjà personnalisés ne sont jamais écrasés).
    pub parametres: Vec<(String, Value)>,
    pub parametres_conserves: Vec<String>,
}

impl PgEnt {
    pub fn structure_prereglages(&self) -> Vec<Prereglage> {
        prereglages()
    }

    /// STR-02 : aperçu (`apercu = true`, aucune écriture) ou application d'un préréglage. Le
    /// profil doit exister (identité d'abord) et **n'avoir jamais reçu de préréglage** : on ne
    /// réapplique pas sur des données existantes. Ne crée ni site, ni salle, ni classe.
    pub async fn structure_prereglage_appliquer(
        &self,
        a: &Acteur<'_>,
        code: &str,
        apercu: bool,
    ) -> Result<ApercuPrereglage, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        let pr = prereglages()
            .into_iter()
            .find(|p| p.code == code)
            .ok_or_else(introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let profil = lire_profil(&mut tx, a.etablissement_id, true)
            .await?
            .ok_or_else(conflit)?;
        if profil.profil_preregle.is_some() {
            return Err(conflit());
        }
        let existants: Vec<String> =
            sqlx::query_scalar("SELECT cle FROM ent_parametre WHERE etablissement_id = $1")
                .bind(a.etablissement_id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        let (a_poser, conserves): (Vec<_>, Vec<_>) = pr
            .parametres
            .iter()
            .partition(|(c, _)| !existants.iter().any(|e| e == c));
        let rapport = ApercuPrereglage {
            code: pr.code.to_string(),
            applique: !apercu,
            champs: json!({
                "secteur": pr.secteur, "degres": pr.degres, "types": pr.types, "jours_ouvres": pr.jours_ouvres
            }),
            parametres: a_poser
                .iter()
                .map(|(c, v)| (c.to_string(), v.clone()))
                .collect(),
            parametres_conserves: conserves.iter().map(|(c, _)| c.to_string()).collect(),
        };
        if apercu {
            tx.commit().await.map_err(db)?;
            return Ok(rapport);
        }
        // Un contrat n'a de sens que sous contrat : on le retire si le secteur change.
        sqlx::query(
            "UPDATE ent_etablissement_profil SET secteur = $2, degres = $3, types = $4,
                    profil_preregle = $5, contrat_type = CASE WHEN $2 = 'prive_sous_contrat' THEN contrat_type END,
                    version = version + 1, modifie_par = $6, modifie_le = now()
              WHERE etablissement_id = $1",
        )
        .bind(a.etablissement_id)
        .bind(pr.secteur)
        .bind(pr.degres.iter().map(|s| s.to_string()).collect::<Vec<_>>())
        .bind(pr.types.iter().map(|s| s.to_string()).collect::<Vec<_>>())
        .bind(pr.code)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        ecrire_jours_ouvres(&mut tx, a.etablissement_id, &pr.jours_ouvres).await?;
        for (cle, valeur) in &a_poser {
            let def = definition(cle).ok_or_else(invalide)?;
            sqlx::query(
                "INSERT INTO ent_parametre (etablissement_id, cle, type_param, valeur_entier, valeur_booleen,
                        valeur_heure, version, socle_proprietaire, modifie_par)
                 VALUES ($1,$2,$3,$6,$7,$8::text::time,1,$4,$5) ON CONFLICT DO NOTHING",
            )
            .bind(a.etablissement_id)
            .bind(*cle)
            .bind(nom_type(def.type_param))
            .bind(def.socle_proprietaire)
            .bind(a.user_id)
            .bind(valeur_typee(valeur).0)
            .bind(valeur_typee(valeur).1)
            .bind(valeur_typee(valeur).2)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        journaliser(
            &mut tx,
            a,
            "prereglage",
            pr.code,
            "applique",
            Some(json_profil(&profil)),
            Some(json!({ "champs": rapport.champs, "parametres": rapport.parametres })),
        )
        .await?;
        let ev = publier(
            &mut tx,
            a,
            "referentiel.prereglages_appliques",
            a.etablissement_id,
            json!({ "code": pr.code }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(rapport)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uai_format() {
        assert!(uai_valide("0751234A"));
        assert!(!uai_valide("075123A"));
        assert!(!uai_valide("0751234a"));
        assert!(!uai_valide("07512345"));
    }

    #[test]
    fn semaine_type_validee() {
        assert!(jours_ouvres_valides(
            &json!({"lun": ["matin", "apres_midi"], "mer": ["matin"]})
        ));
        assert!(!jours_ouvres_valides(&json!({})));
        assert!(!jours_ouvres_valides(&json!({"lun": []})));
        assert!(!jours_ouvres_valides(&json!({"xxx": ["matin"]})));
        assert!(!jours_ouvres_valides(&json!({"lun": ["matin", "matin"]})));
        assert!(!jours_ouvres_valides(&json!({"lun": ["soir"]})));
        assert!(!jours_ouvres_valides(&json!(["lun"])));
    }

    #[test]
    fn prereglages_valides_et_cles_connues() {
        for p in prereglages() {
            assert!(jours_ouvres_valides(&p.jours_ouvres), "{}", p.code);
            assert!(SECTEURS.contains(&p.secteur));
            for (c, v) in &p.parametres {
                let d = definition(c).unwrap_or_else(|| panic!("clé {c}"));
                valider_valeur(&d, v).unwrap();
            }
        }
    }

    #[test]
    fn registre_defauts_valides() {
        for d in registre() {
            valider_valeur(&d, &d.defaut).unwrap_or_else(|_| panic!("défaut de {}", d.cle));
        }
    }
}
