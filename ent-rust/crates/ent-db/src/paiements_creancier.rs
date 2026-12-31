//! Paiements, lot P3a : créancier SEPA versionné et pré-notification prouvée (`25_PAIEMENTS.md` §7.3 ; R-P2, R-P6 ; S-172 ;
//! migration 5505).
//!
//! | Commande / lecture                        | Qui                                  | Effet                                                    |
//! |-------------------------------------------|--------------------------------------|----------------------------------------------------------|
//! | `proposer_creancier_for_actor`            | `facturation.parametrer`             | nouvelle version `en_attente_second`, alerte aux comptables |
//! | `valider_creancier_for_actor`             | `facturation.exporter` (★, N3), **autre personne** | version `actif`, délai de 24 h si le compte change |
//! | `refuser_creancier_for_actor`             | N3, ou le proposant                   | version `refuse`, motif                                  |
//! | `preparer_prenotifications_for_actor`     | `facturation.gerer`                  | annuelle ou spécifique, remise in-app + e-mail            |
//! | `remise_courrier_for_actor`               | `facturation.gerer`                  | preuve par courrier (jour et référence)                  |
//! | `annuler_prenotification_for_actor`       | `facturation.gerer`                  | annulation motivée (la dernière non annulée fait foi)     |
//!
//! Garanties : l'IBAN et le BIC du créancier sont chiffrés (jamais rendus) ; une version ne se modifie jamais ; le second
//! validateur n'est pas le proposant (contrainte en base) ; le premier lot sur un **nouveau compte** attend 24 h
//! (`utilisable_des`) ; la remise d'une pré-notification n'est « prouvée » que par l'in-app **et** l'e-mail, ou par un
//! courrier attesté ; l'échéancier annoncé est en ajout seul : un changement de montant ou de date = une pré-notification
//! **spécifique** ; la règle R-P6 vit en base (`ent_pay_echeance_prenotifiee`). Les instants sont **injectés** (règle 33).
//! Droits : comme P2, la bascule vers `paiements.*` se fait une seule fois au lot P1d.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::Action;
use ent_events::AggregateKind;
use ent_types::paiements_prelevements::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::champs_chiffres::ChampsSensibles;
use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::facturation_comptes_eleve::mandat_a_prelever;
use crate::finances::{
    aujourd_hui, comptes_payeurs, conflit, db, echeances_couvertes, euros, introuvable, invalide,
    mode_paiement, notifier_payeurs, params_tx, publier, verrou_foyer, FactureRow, SELECT_FACTURE,
};
use crate::outbox::Causalite;
use crate::paiements_pain008::jour_ouvre_suivant_ou_egal;
use crate::service::{EntDbError, PgEnt};

const T_CREANCIER: &str = "ent_pay_creancier";
const USAGE_EMPREINTE: &str = "iban-empreinte:v1";
/// Délai avant le premier lot sur un nouveau compte du créancier (R-P2).
pub const DELAI_NOUVEAU_COMPTE_HEURES: i64 = 24;
/// Délai minimal de pré-notification que le contrat peut ramener (S-172, borne basse).
pub const DELAI_MIN_JOURS: i16 = 2;

pub const EVT_CREANCIER_PROPOSE: &str = "paiements.creancier_propose";
pub const EVT_CREANCIER_VALIDE: &str = "paiements.creancier_valide";
pub const EVT_CREANCIER_REFUSE: &str = "paiements.creancier_refuse";
pub const EVT_PRENOTIFICATION: &str = "paiements.prenotification_creee";
pub const EVT_PRENOTIFICATION_PROUVEE: &str = "paiements.prenotification_prouvee";
pub const EVT_PRENOTIFICATION_ANNULEE: &str = "paiements.prenotification_annulee";

/// Événement sans montant ni IBAN : identifiants seulement.
pub(crate) async fn evt(
    conn: &mut PgConnection,
    etab: Uuid,
    nom: &str,
    objet: Uuid,
    actor: Option<Uuid>,
    extra: &[(&str, String)],
) -> Result<Uuid, EntDbError> {
    let mut p = serde_json::Map::new();
    p.insert("objet_id".into(), json!(objet));
    for (k, v) in extra {
        p.insert((*k).into(), json!(v));
    }
    let e = publier(
        conn,
        etab,
        nom,
        AggregateKind::Facture,
        objet,
        None,
        serde_json::Value::Object(p),
        actor,
        Causalite::default(),
    )
    .await?;
    Ok(e.id)
}

pub(crate) fn motif_valide(m: &str) -> Result<String, EntDbError> {
    let t = m.trim();
    if t.is_empty() {
        return Err(invalide("un motif est obligatoire"));
    }
    if t.chars().count() > 300 {
        return Err(invalide("motif trop long"));
    }
    Ok(t.to_string())
}

/// Les comptes de l'établissement qui portent `action` (rôles D-017 compris), hors familles.
pub(crate) async fn comptes_avec_action(
    ent: &PgEnt,
    conn: &mut PgConnection,
    etab: Uuid,
    action: Action,
) -> Result<Vec<Uuid>, EntDbError> {
    let membres: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT m.user_id, m.role FROM ent_membership m
          WHERE m.etablissement_id = $1 AND m.role NOT IN ('parent', 'eleve') AND COALESCE(m.etat, 'ouvert') = 'ouvert'
            AND (m.date_fin IS NULL OR m.date_fin >= $2)",
    )
    .bind(etab)
    .bind(aujourd_hui())
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut out = Vec::new();
    for (u, role) in membres {
        let droits = ent
            .droits_effectifs_conn(&mut *conn, etab, u, &role)
            .await?;
        if droits.iter().any(|d| {
            d.action == action
                || (action == Action::FacturationLire && d.action == Action::FacturationGerer)
        }) && !out.contains(&u)
        {
            out.push(u);
        }
    }
    Ok(out)
}

async fn alerter(
    ent: &PgEnt,
    conn: &mut PgConnection,
    etab: Uuid,
    evenement: Uuid,
    kind: &str,
    titre: &str,
    corps: &str,
) -> Result<i64, EntDbError> {
    let mut n = 0;
    for u in comptes_avec_action(ent, conn, etab, Action::FacturationGerer).await? {
        let r = sqlx::query(
            "INSERT INTO ent_notification (id, etablissement_id, destinataire_user_id, kind, titre, corps, source_event_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (source_event_id, destinataire_user_id, kind) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(u)
        .bind(kind)
        .bind(titre)
        .bind(corps)
        .bind(evenement)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        n += r.rows_affected() as i64;
    }
    Ok(n)
}

fn serie_valide(s: &Option<String>) -> Result<String, EntDbError> {
    let t = s
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .unwrap_or("principale");
    if t.chars().count() > 40 {
        return Err(invalide("série trop longue"));
    }
    Ok(t.to_string())
}

fn texte_borne(s: &str, max: usize, msg: &'static str) -> Result<String, EntDbError> {
    let t = s.trim();
    if t.is_empty() || t.chars().count() > max {
        return Err(invalide(msg));
    }
    Ok(t.to_string())
}

/// ICS : deux lettres, deux chiffres, trois caractères d'activité, identifiant national ; 35 caractères au plus.
pub fn ics_valide(ics: &str) -> Result<String, EntDbError> {
    let t: String = ics
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    let c: Vec<char> = t.chars().collect();
    let ok = c.len() >= 8
        && c.len() <= 35
        && c[0].is_ascii_uppercase()
        && c[1].is_ascii_uppercase()
        && c[2].is_ascii_digit()
        && c[3].is_ascii_digit()
        && c.iter().skip(4).all(|x| x.is_ascii_alphanumeric());
    if !ok {
        return Err(invalide("identifiant créancier SEPA (ICS) invalide"));
    }
    Ok(t)
}

fn bic_valide(b: &Option<String>) -> Result<Option<String>, EntDbError> {
    match b.as_deref().map(|s| {
        s.chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_ascii_uppercase()
    }) {
        None => Ok(None),
        Some(s) if s.is_empty() => Ok(None),
        Some(s)
            if (s.len() == 8 || s.len() == 11) && s.chars().all(|c| c.is_ascii_alphanumeric()) =>
        {
            Ok(Some(s))
        }
        Some(_) => Err(invalide("BIC invalide")),
    }
}

/// Créancier complet (IBAN déchiffré le temps de construire le fichier), jamais renvoyé par l'API.
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub(crate) struct CreancierComplet {
    pub id: Uuid,
    pub serie: String,
    pub version: i32,
    pub nom: String,
    pub ics: String,
    pub iban: String,
    pub bic: Option<String>,
    pub rue: String,
    pub numero: Option<String>,
    pub code_postal: String,
    pub ville: String,
    pub pays: String,
    pub etat: String,
    pub utilisable_des: Option<DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
struct LigneCreancier {
    id: Uuid,
    serie: String,
    version: i32,
    nom: String,
    ics: String,
    iban: String,
    bic: Option<String>,
    iban_empreinte: String,
    adresse_rue: String,
    adresse_numero: Option<String>,
    adresse_code_postal: String,
    adresse_ville: String,
    adresse_pays: String,
    etat: String,
    propose_par: Uuid,
    propose_le: DateTime<Utc>,
    valide_par: Option<Uuid>,
    valide_le: Option<DateTime<Utc>>,
    motif: Option<String>,
    utilisable_des: Option<DateTime<Utc>>,
}

const COLS_CREANCIER: &str = "id, serie, version, nom, ics, iban, bic, iban_empreinte, adresse_rue, adresse_numero, adresse_code_postal,
    adresse_ville, adresse_pays, etat, propose_par, propose_le, valide_par, valide_le, motif, utilisable_des";

impl LigneCreancier {
    fn complet(&self, champs: &ChampsSensibles) -> Result<CreancierComplet, EntDbError> {
        Ok(CreancierComplet {
            id: self.id,
            serie: self.serie.clone(),
            version: self.version,
            nom: self.nom.clone(),
            ics: self.ics.clone(),
            iban: champs.ouvrir(T_CREANCIER, "iban", self.id, &self.iban)?,
            bic: champs.ouvrir_opt(T_CREANCIER, "bic", self.id, self.bic.clone())?,
            rue: self.adresse_rue.clone(),
            numero: self.adresse_numero.clone(),
            code_postal: self.adresse_code_postal.clone(),
            ville: self.adresse_ville.clone(),
            pays: self.adresse_pays.clone(),
            etat: self.etat.clone(),
            utilisable_des: self.utilisable_des,
        })
    }

    fn dto(
        &self,
        champs: &ChampsSensibles,
        maintenant: DateTime<Utc>,
    ) -> Result<CreancierDto, EntDbError> {
        let iban = champs.ouvrir(T_CREANCIER, "iban", self.id, &self.iban)?;
        Ok(CreancierDto {
            id: self.id,
            serie: self.serie.clone(),
            version: self.version,
            nom: self.nom.clone(),
            ics: self.ics.clone(),
            iban_masque: domain_eleve::masquer_iban(&iban),
            bic: champs.ouvrir_opt(T_CREANCIER, "bic", self.id, self.bic.clone())?,
            adresse: AdresseCreancierDto {
                rue: self.adresse_rue.clone(),
                numero: self.adresse_numero.clone(),
                code_postal: self.adresse_code_postal.clone(),
                ville: self.adresse_ville.clone(),
                pays: Some(self.adresse_pays.clone()),
            },
            etat: self.etat.clone(),
            propose_par: self.propose_par,
            propose_le: self.propose_le,
            valide_par: self.valide_par,
            valide_le: self.valide_le,
            motif: self.motif.clone(),
            utilisable_des: self.utilisable_des,
            utilisable: self.etat == "actif"
                && self.utilisable_des.is_some_and(|d| d <= maintenant),
        })
    }
}

/// Le créancier actif d'une série ; `None` s'il n'y en a pas.
pub(crate) async fn creancier_actif(
    conn: &mut PgConnection,
    etab: Uuid,
    serie: &str,
) -> Result<Option<CreancierComplet>, EntDbError> {
    let l: Option<LigneCreancier> = sqlx::query_as(&format!(
        "SELECT {COLS_CREANCIER} FROM ent_pay_creancier WHERE etablissement_id = $1 AND serie = $2 AND etat = 'actif'"
    ))
    .bind(etab)
    .bind(serie)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    l.map(|l| l.complet(&ChampsSensibles::depuis_env()))
        .transpose()
}

/// Ancien chemin d'export : rien ne part tant qu'un créancier n'a pas été validé à deux, et l'IBAN d'un fichier
/// bancaire (`iban`, absent pour un CSV) doit être le sien, pas seulement celui des paramètres (réglable par un seul).
pub(crate) async fn exiger_creancier_valide(
    conn: &mut PgConnection,
    etab: Uuid,
    iban: Option<&str>,
) -> Result<(), EntDbError> {
    let actifs: Vec<LigneCreancier> = sqlx::query_as(&format!(
        "SELECT {COLS_CREANCIER} FROM ent_pay_creancier
          WHERE etablissement_id = $1 AND etat = 'actif' AND utilisable_des <= now()"
    ))
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    if actifs.is_empty() {
        return Err(conflit(
            "aucun créancier validé : faites-le proposer puis valider dans Prélèvements avant d'exporter",
        ));
    }
    let Some(iban) = iban else { return Ok(()) };
    let champs = ChampsSensibles::depuis_env();
    let attendu = domain_eleve::normalize_iban(iban).ok();
    for l in &actifs {
        if domain_eleve::normalize_iban(&l.complet(&champs)?.iban).ok() == attendu {
            return Ok(());
        }
    }
    Err(conflit(
        "l'IBAN des paramètres n'est pas celui du créancier validé : exportez avec le créancier validé (lots de paiement)",
    ))
}

#[cfg(any(test, feature = "labo"))]
impl PgEnt {
    /// Essais : un créancier déjà validé à deux et utilisable.
    pub async fn labo_creancier_valide(&self, etab: Uuid, iban: &str) -> Result<(), EntDbError> {
        let id = Uuid::new_v4();
        let scelle = ChampsSensibles::depuis_env().sceller(T_CREANCIER, "iban", id, iban)?;
        let mut tx = crate::TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_pay_creancier (id, etablissement_id, version, nom, ics, iban, iban_empreinte, adresse_rue,
                    adresse_code_postal, adresse_ville, etat, propose_par, valide_par, valide_le, actif_le, utilisable_des)
             VALUES ($1, $2, 1, 'Créancier de test', 'FR12ZZZ123456', $3, 'labo', 'rue', '14000', 'Caen', 'actif',
                     gen_random_uuid(), gen_random_uuid(), now(), now(), now() - interval '1 hour') ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(scelle)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

pub(crate) async fn creancier_par_id(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<CreancierComplet, EntDbError> {
    let l: LigneCreancier = sqlx::query_as(&format!(
        "SELECT {COLS_CREANCIER} FROM ent_pay_creancier WHERE etablissement_id = $1 AND id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    l.complet(&ChampsSensibles::depuis_env())
}

impl PgEnt {
    pub async fn creanciers_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<CreancierDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let l: Vec<LigneCreancier> = sqlx::query_as(&format!(
            "SELECT {COLS_CREANCIER} FROM ent_pay_creancier WHERE etablissement_id = $1 ORDER BY serie, version DESC LIMIT 200"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let champs = ChampsSensibles::depuis_env();
        let maintenant = Utc::now();
        l.iter().map(|x| x.dto(&champs, maintenant)).collect()
    }

    pub async fn proposer_creancier_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ProposerCreancierBody,
    ) -> Result<CreancierDto, EntDbError> {
        self.proposer_creancier(etab, actor, role, b, Utc::now())
            .await
    }

    /// R-P2 : proposition d'une nouvelle version (nom, ICS, IBAN, BIC, adresse structurée), à faire valider par une autre personne.
    pub async fn proposer_creancier(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ProposerCreancierBody,
        maintenant: DateTime<Utc>,
    ) -> Result<CreancierDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationParametrer)
            .await?;
        let serie = serie_valide(&b.serie)?;
        let nom = texte_borne(&b.nom, 140, "nom du créancier invalide")?;
        let ics = ics_valide(&b.ics)?;
        let iban = domain_eleve::normalize_iban(&b.iban).map_err(|_| invalide("IBAN invalide"))?;
        let bic = bic_valide(&b.bic)?;
        let rue = texte_borne(&b.adresse.rue, 70, "rue du créancier invalide")?;
        let numero = b
            .adresse
            .numero
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if numero.as_ref().is_some_and(|n| n.chars().count() > 16) {
            return Err(invalide("numéro de voie trop long"));
        }
        let cp = texte_borne(&b.adresse.code_postal, 16, "code postal invalide")?;
        let ville = texte_borne(&b.adresse.ville, 35, "ville invalide")?;
        let pays = b
            .adresse
            .pays
            .as_deref()
            .map(|p| p.trim().to_ascii_uppercase())
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| "FR".into());
        if pays.len() != 2 || !pays.chars().all(|c| c.is_ascii_uppercase()) {
            return Err(invalide("pays : code à deux lettres"));
        }
        let champs = ChampsSensibles::depuis_env();
        let empreinte = champs.empreinte(USAGE_EMPREINTE, &iban)?;
        let mut tx = self.fin_tx(etab).await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("creancier:{etab}:{serie}"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let (attente,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_pay_creancier WHERE etablissement_id = $1 AND serie = $2 AND etat = 'en_attente_second'")
            .bind(etab)
            .bind(&serie)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if attente > 0 {
            return Err(conflit(
                "une proposition de créancier attend déjà sa validation pour cette série",
            ));
        }
        let (version,): (i32,) = sqlx::query_as("SELECT COALESCE(max(version), 0)::int + 1 FROM ent_pay_creancier WHERE etablissement_id = $1 AND serie = $2")
            .bind(etab)
            .bind(&serie)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_pay_creancier (id, etablissement_id, serie, version, nom, ics, iban, bic, iban_empreinte, adresse_rue, adresse_numero,
                    adresse_code_postal, adresse_ville, adresse_pays, etat, propose_par, propose_le, cree_le)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,'en_attente_second',$15,$16,$16)",
        )
        .bind(id)
        .bind(etab)
        .bind(&serie)
        .bind(version)
        .bind(&nom)
        .bind(&ics)
        .bind(champs.sceller(T_CREANCIER, "iban", id, &iban)?)
        .bind(champs.sceller_opt(T_CREANCIER, "bic", id, bic.as_deref())?)
        .bind(&empreinte)
        .bind(&rue)
        .bind(&numero)
        .bind(&cp)
        .bind(&ville)
        .bind(&pays)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let e = evt(
            &mut tx,
            etab,
            EVT_CREANCIER_PROPOSE,
            id,
            Some(actor),
            &[("serie", serie.clone())],
        )
        .await?;
        alerter(
            self,
            &mut tx,
            etab,
            e,
            "paiements.creancier_a_valider",
            "Créancier SEPA : validation demandée",
            "Une modification du créancier de prélèvement attend la validation d'une seconde personne habilitée.",
        )
        .await?;
        journaliser_tx(&mut tx, &Acte::new(etab, Some(actor), role, Chemin::Finances, "creancier.proposer", "creancier").objet(id)
            .detail(&format!("version {version} proposée (série {serie}) ; coordonnées bancaires non journalisées")))
        .await?;
        let l: LigneCreancier = sqlx::query_as(&format!("SELECT {COLS_CREANCIER} FROM ent_pay_creancier WHERE etablissement_id = $1 AND id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        l.dto(&champs, maintenant)
    }

    pub async fn valider_creancier_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<CreancierDto, EntDbError> {
        self.valider_creancier(etab, actor, role, id, Utc::now())
            .await
    }

    /// Seconde validation (N3) : la version devient `actif` ; si le compte change, le premier lot attend 24 h.
    pub async fn valider_creancier(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<CreancierDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        let l: LigneCreancier = sqlx::query_as(&format!("SELECT {COLS_CREANCIER} FROM ent_pay_creancier WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"))
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if l.etat != "en_attente_second" {
            return Err(conflit("cette version n'attend pas de validation"));
        }
        if crate::individu::meme_individu(&mut tx, etab, l.propose_par, actor).await? {
            return Err(conflit(
                "la validation doit venir d'une autre personne que celle qui a proposé",
            ));
        }
        let precedent: Option<LigneCreancier> = sqlx::query_as(&format!(
            "SELECT {COLS_CREANCIER} FROM ent_pay_creancier WHERE etablissement_id = $1 AND serie = $2 AND etat = 'actif' FOR UPDATE"
        ))
        .bind(etab)
        .bind(&l.serie)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let compte_change = match &precedent {
            Some(p) => p.iban_empreinte != l.iban_empreinte,
            None => false,
        };
        if let Some(p) = &precedent {
            sqlx::query("UPDATE ent_pay_creancier SET etat = 'remplace' WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(p.id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        let utilisable = if compte_change {
            maintenant + Duration::hours(DELAI_NOUVEAU_COMPTE_HEURES)
        } else {
            maintenant
        };
        sqlx::query(
            "UPDATE ent_pay_creancier SET etat = 'actif', valide_par = $3, valide_le = $4, actif_le = $4, utilisable_des = $5
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(actor)
        .bind(maintenant)
        .bind(utilisable)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let e = evt(
            &mut tx,
            etab,
            EVT_CREANCIER_VALIDE,
            id,
            Some(actor),
            &[("compte_change", compte_change.to_string())],
        )
        .await?;
        alerter(
            self,
            &mut tx,
            etab,
            e,
            "paiements.creancier_change",
            "Créancier SEPA modifié",
            if compte_change {
                "Le compte du créancier a changé : le prochain lot de prélèvements ne pourra être préparé que 24 h après cette validation."
            } else {
                "Les informations du créancier de prélèvement ont été modifiées (même compte)."
            },
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "creancier.valider",
                "creancier",
            )
            .objet(id)
            .detail(&format!(
                "version {} validée{}",
                l.version,
                if compte_change {
                    ", nouveau compte : 24 h avant le premier lot"
                } else {
                    ""
                }
            )),
        )
        .await?;
        let l: LigneCreancier = sqlx::query_as(&format!("SELECT {COLS_CREANCIER} FROM ent_pay_creancier WHERE etablissement_id = $1 AND id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        l.dto(&champs, maintenant)
    }

    pub async fn refuser_creancier_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        motif: &str,
    ) -> Result<CreancierDto, EntDbError> {
        let motif = motif_valide(motif)?;
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        let l: LigneCreancier = sqlx::query_as(&format!("SELECT {COLS_CREANCIER} FROM ent_pay_creancier WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"))
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        // Le proposant retire sa proposition ; une autre personne habilitée (N3) la refuse.
        let autorise = if l.propose_par == actor {
            self.fin_exiger(etab, actor, role, Action::FacturationParametrer)
                .await
                .is_ok()
        } else {
            self.fin_exiger(etab, actor, role, Action::FacturationExporter)
                .await
                .is_ok()
        };
        if !autorise {
            return Err(EntDbError::Forbidden);
        }
        if l.etat != "en_attente_second" {
            return Err(conflit("cette version n'attend pas de validation"));
        }
        sqlx::query("UPDATE ent_pay_creancier SET etat = 'refuse', motif = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        evt(&mut tx, etab, EVT_CREANCIER_REFUSE, id, Some(actor), &[]).await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "creancier.refuser",
                "creancier",
            )
            .objet(id)
            .motif(&motif),
        )
        .await?;
        let l: LigneCreancier = sqlx::query_as(&format!("SELECT {COLS_CREANCIER} FROM ent_pay_creancier WHERE etablissement_id = $1 AND id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        l.dto(&champs, Utc::now())
    }
}

// ── Pré-notifications ───────────────────────────────────────────────────────────────────────────────────────────

#[derive(sqlx::FromRow)]
struct LignePrenotification {
    id: Uuid,
    foyer_id: Uuid,
    foyer: Option<String>,
    rum: String,
    nature: String,
    delai_jours: i16,
    remise_in_app_le: Option<DateTime<Utc>>,
    remise_email_le: Option<DateTime<Utc>>,
    remise_courrier_le: Option<DateTime<Utc>>,
    courrier_reference: Option<String>,
    remise_prouvee_le: Option<DateTime<Utc>>,
    annulee_le: Option<DateTime<Utc>>,
    cree_le: DateTime<Utc>,
}

const SELECT_PRENOTIFICATION: &str = "SELECT p.id, p.foyer_id, fo.libelle AS foyer, m.rum, p.nature, p.delai_jours, p.remise_in_app_le,
        p.remise_email_le, p.remise_courrier_le, p.courrier_reference, p.remise_prouvee_le, p.annulee_le, p.cree_le
   FROM ent_pay_prenotification p
   JOIN ent_fac_sepa_mandat m ON m.etablissement_id = p.etablissement_id AND m.id = p.mandat_id
   LEFT JOIN ent_foyer fo ON fo.id = p.foyer_id AND fo.etablissement_id = p.etablissement_id";

pub(crate) fn nom_foyer(l: &Option<String>, foyer: Uuid) -> String {
    l.clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("Foyer {}", &foyer.simple().to_string()[..8]))
}

async fn dto_prenotification(
    conn: &mut PgConnection,
    etab: Uuid,
    l: LignePrenotification,
) -> Result<PrenotificationDto, EntDbError> {
    let lignes: Vec<(Uuid, String, String, i64, NaiveDate)> = sqlx::query_as(
        "SELECT l.echeance_id, f.numero, e.libelle, l.montant_centimes, l.date_prevue
           FROM ent_pay_prenotification_echeance l
           JOIN ent_fac_facture f ON f.id = l.facture_id AND f.etablissement_id = l.etablissement_id
           JOIN ent_fac_echeance e ON e.id = l.echeance_id AND e.etablissement_id = l.etablissement_id
          WHERE l.etablissement_id = $1 AND l.prenotification_id = $2 ORDER BY l.date_prevue, f.numero, e.rang",
    )
    .bind(etab)
    .bind(l.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let statut = if l.annulee_le.is_some() {
        "annulee"
    } else if l.remise_prouvee_le.is_some() {
        "remise_prouvee"
    } else {
        "a_remettre"
    };
    Ok(PrenotificationDto {
        id: l.id,
        foyer_id: l.foyer_id,
        foyer: nom_foyer(&l.foyer, l.foyer_id),
        rum: l.rum,
        nature: l.nature,
        delai_jours: l.delai_jours,
        echeances: lignes
            .into_iter()
            .map(
                |(echeance_id, facture_numero, libelle, montant_centimes, date_prevue)| {
                    EcheancePrenotifieeDto {
                        echeance_id,
                        facture_numero,
                        libelle,
                        montant_centimes,
                        date_prevue,
                    }
                },
            )
            .collect(),
        remise_in_app_le: l.remise_in_app_le,
        remise_email_le: l.remise_email_le,
        remise_courrier_le: l.remise_courrier_le,
        courrier_reference: l.courrier_reference,
        remise_prouvee_le: l.remise_prouvee_le,
        annulee_le: l.annulee_le,
        statut: statut.into(),
        cree_le: l.cree_le,
    })
}

async fn prenotification_dto_par_id(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<PrenotificationDto, EntDbError> {
    let l: LignePrenotification = sqlx::query_as(&format!(
        "{SELECT_PRENOTIFICATION} WHERE p.etablissement_id = $1 AND p.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    dto_prenotification(conn, etab, l).await
}

/// Pose la preuve complète si elle l'est (in-app **et** e-mail, ou courrier) ; renvoie vrai si la preuve vient d'être posée.
pub(crate) async fn completer_preuve(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<bool, EntDbError> {
    let r = sqlx::query(
        "UPDATE ent_pay_prenotification SET remise_prouvee_le = GREATEST(COALESCE(remise_in_app_le, $3), COALESCE(remise_email_le, $3))
          WHERE etablissement_id = $1 AND id = $2 AND remise_prouvee_le IS NULL AND annulee_le IS NULL
            AND remise_in_app_le IS NOT NULL AND remise_email_le IS NOT NULL",
    )
    .bind(etab)
    .bind(id)
    .bind(maintenant)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(r.rows_affected() > 0)
}

/// Échéance candidate à une pré-notification.
struct Candidate {
    facture: FactureRow,
    echeance: Uuid,
    montant: i64,
    date_prevue: NaiveDate,
    specifique: bool,
}

impl PgEnt {
    pub async fn prenotifications_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Option<Uuid>,
    ) -> Result<Vec<PrenotificationDto>, EntDbError> {
        let staff = self
            .fin_exiger(etab, actor, role, Action::FacturationLire)
            .await
            .is_ok();
        let famille = matches!(
            ent_auth::Role::parse(role),
            Some(ent_auth::Role::Parent | ent_auth::Role::Eleve)
        );
        if !staff && !famille {
            return Err(EntDbError::Forbidden);
        }
        let foyers: Vec<Uuid> = if staff {
            Vec::new()
        } else {
            self.foyer_ids_payeur(etab, actor).await?
        };
        let mut tx = self.fin_tx(etab).await?;
        let lignes: Vec<LignePrenotification> = sqlx::query_as(&format!(
            "{SELECT_PRENOTIFICATION} WHERE p.etablissement_id = $1 AND ($2::uuid IS NULL OR p.foyer_id = $2)
                AND ($3 OR p.foyer_id = ANY($4)) ORDER BY p.cree_le DESC LIMIT 500"
        ))
        .bind(etab)
        .bind(foyer)
        .bind(staff)
        .bind(&foyers)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for l in lignes {
            out.push(dto_prenotification(&mut tx, etab, l).await?);
        }
        Ok(out)
    }

    pub async fn preparer_prenotifications_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PreparerPrenotificationsBody,
    ) -> Result<RapportPrenotificationsDto, EntDbError> {
        self.preparer_prenotifications(etab, actor, role, b.foyer_id, aujourd_hui(), Utc::now())
            .await
    }

    /// Prépare, remet et prouve les pré-notifications. `jour` et `maintenant` sont injectés (règle 33).
    ///
    /// Pour chaque foyer au mandat utilisable : les échéances à venir, non couvertes et non prélevées, sont annoncées avec leur
    /// **jour de prélèvement** (jour ouvré suivant l'échéance). Une échéance jamais annoncée part dans l'annuelle ; une échéance
    /// déjà annoncée dont le montant ou le jour a changé part dans une **spécifique**. Une échéance trop proche (délai S-172
    /// non respecté) est écartée avec son explication.
    pub async fn preparer_prenotifications(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Option<Uuid>,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<RapportPrenotificationsDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        self.prenotifier_apres_droit(etab, actor, role, foyer, jour, maintenant)
            .await
    }

    /// Le droit a été vérifié par l'appelant (préparation à la main, ou émission des factures : PAY-127).
    pub(crate) async fn prenotifier_apres_droit(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Option<Uuid>,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<RapportPrenotificationsDto, EntDbError> {
        let mut rapport = RapportPrenotificationsDto::default();
        let mut a_mailer: Vec<(Uuid, Uuid, String, String)> = Vec::new(); // (prenotification, foyer, objet, corps)
        let mut tx = self.fin_tx(etab).await?;
        let p = params_tx(&mut tx, etab).await?;
        let delai = p.jours_prenotification.max(DELAI_MIN_JOURS);
        let foyers: Vec<(Uuid, Option<String>)> = sqlx::query_as(
            "SELECT DISTINCT m.foyer_id, fo.libelle FROM ent_fac_sepa_mandat m
               LEFT JOIN ent_foyer fo ON fo.id = m.foyer_id AND fo.etablissement_id = m.etablissement_id
              WHERE m.etablissement_id = $1 AND m.statut = 'actif' AND ($2::uuid IS NULL OR m.foyer_id = $2) ORDER BY m.foyer_id",
        )
        .bind(etab)
        .bind(foyer)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (foyer_id, libelle) in foyers {
            let nom = nom_foyer(&libelle, foyer_id);
            verrou_foyer(&mut tx, etab, foyer_id).await?;
            let ecarter = |rapport: &mut RapportPrenotificationsDto, motif: String| {
                rapport.ecartes.push(EcartePrenotificationDto {
                    foyer_id,
                    foyer: nom.clone(),
                    motif,
                });
            };
            if mode_paiement(&mut tx, etab, foyer_id).await? == "manuel" {
                ecarter(&mut rapport, "paiement manuel".into());
                continue;
            }
            let (mandat_id, rum) = match mandat_a_prelever(&mut tx, etab, foyer_id).await? {
                Ok(m) => m,
                Err(motif) => {
                    ecarter(&mut rapport, motif.into());
                    continue;
                }
            };
            if comptes_payeurs(&mut tx, etab, foyer_id).await?.is_empty() {
                ecarter(
                    &mut rapport,
                    "aucun payeur joignable : pré-notification impossible".into(),
                );
                continue;
            }
            let factures: Vec<FactureRow> = sqlx::query_as(&format!(
                "{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.foyer_id = $2 AND f.statut = 'emise' AND f.type_piece = 'facture'
                   ORDER BY f.emise_at, f.created_at"
            ))
            .bind(etab)
            .bind(foyer_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let report = crate::finances_sepa::reporte_jusqu_au(&mut tx, etab, foyer_id).await?;
            let mut candidates: Vec<Candidate> = Vec::new();
            for f in factures {
                for (e, couvert) in echeances_couvertes(&mut tx, etab, &f).await? {
                    let reste = e.montant_centimes - couvert;
                    if reste <= 0 || e.prelevement.is_some() {
                        continue;
                    }
                    // Demande de la famille : rien n'est annoncé tant qu'elle attend ; report accepté : la nouvelle date.
                    let due_le = match crate::paiements_demandes::suite_demande(&mut tx, etab, e.id).await? {
                        crate::paiements_demandes::Suite::Libre => e.date_echeance,
                        crate::paiements_demandes::Suite::ReporteeAu(d) => d,
                        crate::paiements_demandes::Suite::Retenue => {
                            ecarter(&mut rapport, format!("facture {} : la famille attend une réponse sur cette échéance", f.numero));
                            continue;
                        }
                    };
                    if due_le < jour {
                        continue;
                    }
                    let date_prevue = jour_ouvre_suivant_ou_egal(due_le);
                    // Famille retirée par la comptabilité : rien ne lui est annoncé.
                    if report.is_some_and(|j| date_prevue <= j) {
                        ecarter(&mut rapport, format!("facture {} : retirée du prélèvement par la comptabilité", f.numero));
                        continue;
                    }
                    let derniere: Option<(i64, NaiveDate)> = sqlx::query_as(
                        "SELECT l.montant_centimes, l.date_prevue FROM ent_pay_prenotification_echeance l
                           JOIN ent_pay_prenotification p ON p.etablissement_id = l.etablissement_id AND p.id = l.prenotification_id
                          WHERE l.etablissement_id = $1 AND l.echeance_id = $2 AND p.annulee_le IS NULL
                          ORDER BY p.cree_le DESC, p.id DESC LIMIT 1",
                    )
                    .bind(etab)
                    .bind(e.id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
                    let specifique = match derniere {
                        Some((m, d)) if d == date_prevue && m >= reste => continue,
                        Some(_) => true,
                        None => false,
                    };
                    if (date_prevue - jour).num_days() < i64::from(delai) {
                        ecarter(
                            &mut rapport,
                            format!("facture {}, échéance du {} : délai de pré-notification de {delai} jours non respecté", f.numero, e.date_echeance.format("%d/%m/%Y")),
                        );
                        continue;
                    }
                    candidates.push(Candidate {
                        facture: f.clone(),
                        echeance: e.id,
                        montant: reste,
                        date_prevue,
                        specifique,
                    });
                }
            }
            for specifique in [false, true] {
                let groupe: Vec<&Candidate> = candidates
                    .iter()
                    .filter(|c| c.specifique == specifique)
                    .collect();
                if groupe.is_empty() {
                    continue;
                }
                let id = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO ent_pay_prenotification (id, etablissement_id, foyer_id, mandat_id, nature, delai_jours, cree_par, cree_le)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                )
                .bind(id)
                .bind(etab)
                .bind(foyer_id)
                .bind(mandat_id)
                .bind(if specifique { "specifique" } else { "annuelle" })
                .bind(delai)
                .bind(actor)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                let mut corps = format!("Prélèvements annoncés sur le mandat {rum} :\n");
                for c in &groupe {
                    sqlx::query(
                        "INSERT INTO ent_pay_prenotification_echeance (id, etablissement_id, prenotification_id, echeance_id, facture_id,
                                montant_centimes, date_prevue, cree_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                    )
                    .bind(Uuid::new_v4())
                    .bind(etab)
                    .bind(id)
                    .bind(c.echeance)
                    .bind(c.facture.id)
                    .bind(c.montant)
                    .bind(c.date_prevue)
                    .bind(maintenant)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                    corps.push_str(&format!(
                        "- le {} : {} (facture {})\n",
                        c.date_prevue.format("%d/%m/%Y"),
                        euros(c.montant),
                        c.facture.numero
                    ));
                }
                let objet = if specifique {
                    "Prélèvement modifié : nouvelle annonce"
                } else {
                    "Vos prélèvements de l'année"
                };
                let e = evt(
                    &mut tx,
                    etab,
                    EVT_PRENOTIFICATION,
                    id,
                    Some(actor),
                    &[(
                        "nature",
                        (if specifique { "specifique" } else { "annuelle" }).to_string(),
                    )],
                )
                .await?;
                let n = notifier_payeurs(
                    &mut tx,
                    etab,
                    foyer_id,
                    e,
                    "paiements.prenotification",
                    objet,
                    &corps,
                )
                .await?;
                if n > 0 {
                    sqlx::query("UPDATE ent_pay_prenotification SET remise_in_app_le = $3 WHERE etablissement_id = $1 AND id = $2")
                        .bind(etab)
                        .bind(id)
                        .bind(maintenant)
                        .execute(&mut *tx)
                        .await
                        .map_err(db)?;
                }
                journaliser_tx(
                    &mut tx,
                    &Acte::new(
                        etab,
                        Some(actor),
                        role,
                        Chemin::Finances,
                        "prenotification.creer",
                        "prenotification",
                    )
                    .objet(id)
                    .foyer(foyer_id)
                    .detail(&format!(
                        "pré-notification {} de {} échéance(s)",
                        if specifique {
                            "spécifique"
                        } else {
                            "annuelle"
                        },
                        groupe.len()
                    )),
                )
                .await?;
                a_mailer.push((id, foyer_id, objet.to_string(), corps));
                rapport.creees += 1;
            }
        }
        tx.commit().await.map_err(db)?;
        // L'e-mail se fait hors transaction (comme le chemin historique), puis la preuve se complète.
        for (id, foyer_id, objet, corps) in a_mailer {
            let email = self
                .mail_pre_notification(etab, actor, foyer_id, id, &objet, &corps)
                .await;
            let mut tx = self.fin_tx(etab).await?;
            if email {
                sqlx::query("UPDATE ent_pay_prenotification SET remise_email_le = $3 WHERE etablissement_id = $1 AND id = $2 AND remise_email_le IS NULL")
                    .bind(etab)
                    .bind(id)
                    .bind(maintenant)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
            if completer_preuve(&mut tx, etab, id, maintenant).await? {
                evt(
                    &mut tx,
                    etab,
                    EVT_PRENOTIFICATION_PROUVEE,
                    id,
                    Some(actor),
                    &[],
                )
                .await?;
                rapport.prouvees += 1;
            } else {
                rapport.a_remettre += 1;
            }
            tx.commit().await.map_err(db)?;
        }
        Ok(rapport)
    }

    /// Envoie l'e-mail aux payeurs du foyer et dit s'il est **prouvé** : envoi réel, ou (builds de labo seulement) enregistrement
    /// à blanc. Aucun e-mail, aucune preuve.
    pub(crate) async fn mail_pre_notification(
        &self,
        etab: Uuid,
        actor: Uuid,
        foyer: Uuid,
        id: Uuid,
        objet: &str,
        corps: &str,
    ) -> bool {
        let Ok(mut tx) = self.fin_tx(etab).await else {
            return false;
        };
        let eleve: Option<(Uuid,)> = sqlx::query_as("SELECT eleve_id FROM ent_fin_payeur_compte WHERE etablissement_id = $1 AND foyer_id = $2 ORDER BY ancien, eleve_id LIMIT 1")
            .bind(etab)
            .bind(foyer)
            .fetch_optional(&mut *tx)
            .await
            .ok()
            .flatten();
        drop(tx);
        let Some((eleve,)) = eleve else { return false };
        let envoye = self
            .notify_payeurs_foyer_mail(
                etab,
                foyer,
                eleve,
                "paiements.prenotification",
                objet,
                corps,
                "prenotification",
                id,
                Some(actor),
                Vec::new(),
            )
            .await
            .unwrap_or(0);
        if envoye == 0 {
            return false;
        }
        let statuts: &[&str] = if cfg!(feature = "labo") {
            &["sent", "dry_run"]
        } else {
            &["sent"]
        };
        let Ok(mut tx) = self.fin_tx(etab).await else {
            return false;
        };
        let n: Option<(i64,)> = sqlx::query_as("SELECT count(*) FROM ent_mail_outbox WHERE etablissement_id = $1 AND source_id = $2 AND kind = 'paiements.prenotification' AND status = ANY($3)")
            .bind(etab)
            .bind(id)
            .bind(statuts)
            .fetch_optional(&mut *tx)
            .await
            .ok()
            .flatten();
        n.is_some_and(|(n,)| n > 0)
    }

    pub async fn remise_courrier_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &RemiseCourrierBody,
    ) -> Result<PrenotificationDto, EntDbError> {
        self.remise_courrier(etab, actor, role, id, b, aujourd_hui())
            .await
    }

    /// Preuve par courrier : le jour de remise et la référence (accusé, recommandé…) sont attestés par la comptabilité.
    pub async fn remise_courrier(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &RemiseCourrierBody,
        jour: NaiveDate,
    ) -> Result<PrenotificationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let reference = texte_borne(
            &b.reference,
            120,
            "référence du courrier obligatoire (120 caractères au plus)",
        )?;
        if b.jour > jour {
            return Err(invalide(
                "la remise par courrier ne peut pas être datée dans le futur",
            ));
        }
        let mut tx = self.fin_tx(etab).await?;
        let l: (Option<DateTime<Utc>>, Option<DateTime<Utc>>, Uuid) = sqlx::query_as(
            "SELECT annulee_le, remise_prouvee_le, foyer_id FROM ent_pay_prenotification WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if l.0.is_some() {
            return Err(conflit("pré-notification annulée"));
        }
        if l.1.is_some() {
            return Err(conflit(
                "la remise de cette pré-notification est déjà prouvée",
            ));
        }
        sqlx::query(
            "UPDATE ent_pay_prenotification SET remise_courrier_le = (($3::date + time '12:00') AT TIME ZONE 'Europe/Paris'),
                    courrier_reference = $4, remise_prouvee_le = (($3::date + time '12:00') AT TIME ZONE 'Europe/Paris')
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(b.jour)
        .bind(&reference)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evt(
            &mut tx,
            etab,
            EVT_PRENOTIFICATION_PROUVEE,
            id,
            Some(actor),
            &[("mode", "courrier".to_string())],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "prenotification.courrier",
                "prenotification",
            )
            .objet(id)
            .foyer(l.2)
            .detail("remise par courrier attestée"),
        )
        .await?;
        let d = prenotification_dto_par_id(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    pub async fn annuler_prenotification_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        motif: &str,
    ) -> Result<PrenotificationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let motif = motif_valide(motif)?;
        let mut tx = self.fin_tx(etab).await?;
        let r: Option<(Uuid,)> = sqlx::query_as(
            "UPDATE ent_pay_prenotification SET annulee_le = now(), annulee_motif = $3
              WHERE etablissement_id = $1 AND id = $2 AND annulee_le IS NULL RETURNING foyer_id",
        )
        .bind(etab)
        .bind(id)
        .bind(&motif)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((foyer,)) = r else {
            return Err(conflit("pré-notification introuvable ou déjà annulée"));
        };
        evt(
            &mut tx,
            etab,
            EVT_PRENOTIFICATION_ANNULEE,
            id,
            Some(actor),
            &[],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "prenotification.annuler",
                "prenotification",
            )
            .objet(id)
            .foyer(foyer)
            .motif(&motif),
        )
        .await?;
        let d = prenotification_dto_par_id(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }
}
