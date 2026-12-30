//! Socle 4, lot A5 : procuration temporaire (ADM-83, R-A16), carte de retrait (ADM-92, R-A15) et fiche de secours
//! (ADM-91, R-A11).
//!
//! * La procuration est **demandée** par un titulaire de l'autorité, **validée** par le secrétariat ; elle vaut à la
//!   remise par la fonction unique `ent_internat_remise` (migration 7031), jamais par une règle réécrite ici.
//! * La carte ne porte qu'un code aléatoire (100 bits) ; la base n'en garde que l'empreinte ; la vérification rejuge la
//!   remise **au jour même** (une autorisation retirée ou une interdiction posée ferme la carte sans révocation).
//! * La fiche de secours est un PDF du jour, nominatif, à détruire ; chaque génération est journalisée.
#![allow(clippy::type_complexity)]

use crate::dossier_personnes::{creer_personne_tx, journal_tx, PersonneSaisie, SourceLien};
use crate::finances::publier;
use crate::internat_nuit::{db, refus};
use crate::internat_sorties::{eleve_majeur_tx, remise_sql_tx, titulaire_libre_tx, QuiTitulaire};
use crate::notifications::{notifier_personne_selon, EnvoiAPlanifier};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, Months, NaiveDate, Timelike, Utc};
use domain_eleve::DomainError;
use ent_auth::{Action, Role};
use ent_events::AggregateKind;
use ent_types::remise_gestes::*;
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashMap};
use uuid::Uuid;

pub const DROITS_PROCURATION: [&str; 4] = [
    "signer_quotidien",
    "justifier_absence",
    "remise",
    "recevoir_urgences",
];
/// Demandes en attente qu'un même compte peut avoir.
const DEMANDES_MAX: i64 = 5;
const LONGUEUR_CODE_CARTE: usize = 20;

const TITRE_AVIS: &str = "Procuration concernant votre enfant";
const CORPS_ACCORDEE: &str =
    "Une procuration temporaire a été enregistrée. Pour toute question, contactez le secrétariat.";
const CORPS_REVOQUEE: &str =
    "Une procuration temporaire a pris fin. Pour toute question, contactez le secrétariat.";

async fn jour_etab(
    conn: &mut PgConnection,
    etab: Uuid,
    instant: DateTime<Utc>,
) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT ($1::timestamptz AT TIME ZONE ent_internat_fuseau($2))::date")
        .bind(instant)
        .bind(etab)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)
}

/// Clé de rapprochement d'un nom : minuscules, sans accents, espaces et traits d'union unifiés.
fn clef_nom(s: &str) -> String {
    let brut: String = s
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            '-' | '\'' | '’' | ',' | '.' => ' ',
            autre => autre,
        })
        .collect();
    brut.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Le texte d'une interdiction désigne-t-il cette personne ? (tous les mots du nom et du prénom s'y trouvent)
fn nom_vise(libelle: &str, nom: &str, prenom: &str) -> bool {
    let l = clef_nom(libelle);
    let mots: Vec<&str> = l.split(' ').collect();
    let cherches = format!("{} {}", clef_nom(nom), clef_nom(prenom));
    let mut n = cherches.split_whitespace().peekable();
    n.peek().is_some() && n.all(|m| mots.contains(&m))
}

/// Code de carte : 20 symboles sans ambiguïté, tirés du générateur du système (UUID v4 ; octets 6 et 8 écartés).
fn generer_code_carte() -> String {
    let mut octets = Vec::with_capacity(28);
    while octets.len() < LONGUEUR_CODE_CARTE {
        let o = Uuid::new_v4().into_bytes();
        octets.extend(
            o.iter()
                .enumerate()
                .filter(|(i, _)| *i != 6 && *i != 8)
                .map(|(_, b)| *b),
        );
    }
    let symboles: Vec<char> = octets
        .iter()
        .take(LONGUEUR_CODE_CARTE)
        .map(|b| crate::documents::ALPHABET_CODE[usize::from(b & 31)] as char)
        .collect();
    symboles
        .chunks(5)
        .map(|c| c.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("-")
}

/// Saisie ou scan ramené au code canonique (sans séparateurs), ou `None` si ce ne peut pas être un code.
fn normaliser_code_carte(saisie: &str) -> Option<String> {
    let c: String = saisie
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    (c.len() == LONGUEUR_CODE_CARTE
        && c.bytes()
            .all(|b| crate::documents::ALPHABET_CODE.contains(&b)))
    .then_some(c)
}

fn empreinte_code(canonique: &str) -> String {
    Sha256::digest(canonique.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn matrice_qr(texte: &str) -> Result<Vec<String>, EntDbError> {
    let q =
        ent_pdf::Qr::encoder(texte.as_bytes()).map_err(|_| refus("code trop long pour un QR"))?;
    let n = q.taille();
    Ok((0..n)
        .map(|y| {
            (0..n)
                .map(|x| if q.module(x, y) { '1' } else { '0' })
                .collect()
        })
        .collect())
}

#[derive(sqlx::FromRow)]
struct LigneProcuration {
    id: Uuid,
    eleve_id: Uuid,
    eleve_nom: String,
    nom: String,
    prenom: String,
    telephone: Option<String>,
    relation: String,
    du: NaiveDate,
    au: NaiveDate,
    droits: Vec<String>,
    statut: String,
    refus_motif: Option<String>,
    cree_le: DateTime<Utc>,
}

const SELECTION_PROCURATION: &str = "SELECT p.id, p.eleve_id, btrim(e.prenom || ' ' || e.nom) AS eleve_nom, p.nom, \
    p.prenom, p.telephone, p.relation, p.du, p.au, p.droits, p.statut, p.refus_motif, p.cree_le \
    FROM ent_procuration p JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id";

fn dto(l: LigneProcuration, jour: NaiveDate) -> ProcurationDto {
    let statut = if l.statut == "active" && l.au < jour {
        "terminee".to_string()
    } else {
        l.statut
    };
    ProcurationDto {
        id: l.id,
        eleve_id: l.eleve_id,
        eleve_nom: l.eleve_nom,
        nom: l.nom,
        prenom: l.prenom,
        telephone: l.telephone,
        relation: l.relation,
        du: l.du,
        au: l.au,
        droits: l.droits,
        statut,
        refus_motif: l.refus_motif,
        cree_le: l.cree_le,
        interdiction: false,
        fiches_proches: Vec::new(),
    }
}

/// La personne (fiche ou nom) est-elle visée par une interdiction non levée de cet élève, sur la période ?
async fn procuration_interdite_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    personne: Option<Uuid>,
    nom: &str,
    prenom: &str,
    du: NaiveDate,
) -> Result<bool, EntDbError> {
    let lignes: Vec<(Option<Uuid>, String, Option<bool>)> = sqlx::query_as(
        "SELECT i.personne_id, COALESCE(p.nom || ' ' || COALESCE(p.prenom, ''), i.personne_libelle, ''), \
                i.personne_id IN (SELECT ent_internat_personne_chaine($1, $4)) \
           FROM ent_eleve_interdiction i \
           LEFT JOIN ent_personne p ON p.etablissement_id = i.etablissement_id AND p.id = i.personne_id \
          WHERE i.etablissement_id = $1 AND i.eleve_id = $2 AND i.levee_le IS NULL AND (i.au IS NULL OR i.au >= $3)",
    )
    .bind(etab)
    .bind(eleve)
    .bind(du)
    .bind(personne)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(lignes.iter().any(|(_, libelle, meme_fiche)| {
        *meme_fiche == Some(true) || nom_vise(libelle, nom, prenom)
    }))
}

/// Avis neutre aux **autres** titulaires (R-A16) : ni nom, ni dates, ni droits.
#[allow(clippy::too_many_arguments)]
async fn prevenir_autres_titulaires(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    demandeur: Uuid,
    jour: NaiveDate,
    evenement: Uuid,
    corps: &'static str,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let comptes: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT DISTINCT user_id FROM ent_eleve_lien \
          WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id IS NOT NULL AND user_id <> $3 AND autorite_parentale \
            AND NOT EXISTS (SELECT 1 FROM ent_personne_reserve r WHERE r.etablissement_id = $1 \
                               AND r.personne_id = ent_eleve_lien.personne_id AND r.ne_pas_solliciter)",
    )
    .bind(etab)
    .bind(eleve)
    .bind(demandeur)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (user_id,) in comptes {
        if titulaire_libre_tx(conn, etab, QuiTitulaire::Compte(user_id), eleve, jour)
            .await?
            .is_none()
        {
            continue;
        }
        notifier_personne_selon(
            &mut *conn,
            EnvoiAPlanifier {
                etablissement_id: etab,
                user_id,
                kind: "procuration",
                titre: TITRE_AVIS,
                corps,
                eleve_id: Some(eleve),
                notification_id: None,
                source_type: "evenement",
                source_id: evenement,
                cle_dedup: format!("evt:{evenement}:procuration"),
                droit_requis: None,
                regroupable: false,
                canaux_voulus: &["push", "email"],
            },
            evenement,
            maintenant,
            false,
        )
        .await?;
    }
    Ok(())
}

impl PgEnt {
    /// Élève d'une procuration ou d'une carte, lu avant de contrôler le droit de l'acteur sur lui.
    async fn eleve_du_geste(
        &self,
        etab: Uuid,
        table: &'static str,
        id: Uuid,
    ) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lu: Option<Uuid> = sqlx::query_scalar(&format!(
            "SELECT eleve_id FROM {table} WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        lu.ok_or_else(|| DomainError::NotFound.into())
    }

    /// Élève visible de l'acteur et existant (un protégé caché est introuvable).
    async fn remise_eleve_visible(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        let (_, caches) = self
            .masquer_proteges(etab, actor, role, &[eleve], "accueil.remise")
            .await?;
        if caches.contains(&eleve) {
            return Err(DomainError::NotFound.into());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(eleve)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        tx.commit().await.map_err(db)?;
        existe
            .map(|_| ())
            .ok_or_else(|| DomainError::NotFound.into())
    }

    // ───────────────────────── Procuration : famille ─────────────────────────

    /// ADM-83 : un titulaire de l'autorité demande une procuration ; rien ne vaut avant la validation.
    pub async fn demander_procuration_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ProcurationDemandeDto,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        if Role::parse(role) != Some(Role::Parent) {
            return Err(EntDbError::Forbidden);
        }
        let saisie = PersonneSaisie {
            nom: b.nom.clone(),
            prenom: Some(b.prenom.clone()),
            telephone: b.telephone.clone(),
            ..Default::default()
        }
        .normaliser()?;
        let Some(prenom) = saisie.prenom.clone() else {
            return Err(refus("le prénom est obligatoire"));
        };
        let relation = b.relation.trim();
        if relation.is_empty() || relation.chars().count() > 60 {
            return Err(refus(
                "lien avec l'enfant obligatoire (60 caractères au plus)",
            ));
        }
        let droits: Vec<String> = DROITS_PROCURATION
            .iter()
            .filter(|d| b.droits.iter().any(|x| x == *d))
            .map(|d| (*d).to_string())
            .collect();
        if droits.is_empty()
            || b.droits
                .iter()
                .any(|x| !DROITS_PROCURATION.contains(&x.as_str()))
        {
            return Err(refus("choisir les droits accordés parmi la liste"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = jour_etab(&mut tx, etab, maintenant).await?;
        let Some(sorties) =
            titulaire_libre_tx(&mut tx, etab, QuiTitulaire::Compte(actor), b.eleve_id, jour)
                .await?
        else {
            return Err(DomainError::NotFound.into());
        };
        if eleve_majeur_tx(&mut tx, etab, b.eleve_id, jour).await?
            || (!sorties && droits.iter().any(|d| d == "remise"))
        {
            return Err(EntDbError::Forbidden);
        }
        if b.du < jour || b.au < b.du {
            return Err(refus("les dates sont passées ou inversées"));
        }
        if b.du
            .checked_add_months(Months::new(3))
            .is_none_or(|max| b.au > max)
        {
            return Err(refus(
                "trois mois au plus ; la procuration se renouvelle par une nouvelle demande",
            ));
        }
        let (personne,): (Uuid,) = sqlx::query_as(
            "SELECT personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3 \
              AND personne_id IS NOT NULL AND autorite_parentale LIMIT 1",
        )
        .bind(etab)
        .bind(b.eleve_id)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let (en_attente,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_procuration WHERE etablissement_id = $1 AND demande_par_user_id = $2 AND statut = 'demandee'",
        )
        .bind(etab)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if en_attente >= DEMANDES_MAX {
            return Err(EntDbError::ConflitDossier(
                "trop de demandes en attente : attendez la réponse de l'établissement",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_procuration (id, etablissement_id, eleve_id, nom, prenom, telephone, relation, \
               demande_par_personne_id, demande_par_user_id, du, au, droits) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)",
        )
        .bind(id)
        .bind(etab)
        .bind(b.eleve_id)
        .bind(&saisie.nom)
        .bind(&prenom)
        .bind(&saisie.telephone)
        .bind(relation)
        .bind(personne)
        .bind(actor)
        .bind(b.du)
        .bind(b.au)
        .bind(&droits)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journal_tx(
            &mut tx,
            etab,
            Some(b.eleve_id),
            "procuration_demandee",
            "Procuration demandée",
            json!({ "procuration_id": id }),
            false,
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Les procurations demandées par ce compte, et elles seules.
    pub async fn mes_procurations_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<ProcurationDto>, EntDbError> {
        if Role::parse(role) != Some(Role::Parent) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = jour_etab(&mut tx, etab, maintenant).await?;
        let sql = format!(
            "{SELECTION_PROCURATION} WHERE p.etablissement_id = $1 AND p.demande_par_user_id = $2 ORDER BY p.cree_le DESC LIMIT 100"
        );
        let lignes = sqlx::query_as::<_, LigneProcuration>(&sql)
            .bind(etab)
            .bind(actor)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes.into_iter().map(|l| dto(l, jour)).collect())
    }

    // ───────────────────────── Procuration : secrétariat ─────────────────────────

    /// Demandes à décider et procurations en cours (`remise.gerer`).
    pub async fn file_procurations_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<ProcurationDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RemiseGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = jour_etab(&mut tx, etab, maintenant).await?;
        let sql = format!(
            "{SELECTION_PROCURATION} WHERE p.etablissement_id = $1 AND (p.statut = 'demandee' \
              OR (p.statut = 'active' AND p.au >= $2)) ORDER BY (p.statut <> 'demandee'), p.cree_le LIMIT 500"
        );
        let lignes = sqlx::query_as::<_, LigneProcuration>(&sql)
            .bind(etab)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let ids: Vec<Uuid> = lignes.iter().map(|l| l.eleve_id).collect();
        let (_, caches) = self
            .masquer_proteges(etab, actor, role, &ids, "procuration")
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut sortie = Vec::new();
        for l in lignes.into_iter().filter(|l| !caches.contains(&l.eleve_id)) {
            let mut d = dto(l, jour);
            if d.statut == "demandee" {
                d.interdiction = procuration_interdite_tx(
                    &mut tx, etab, d.eleve_id, None, &d.nom, &d.prenom, d.du,
                )
                .await?;
                d.fiches_proches = sqlx::query_as::<_, (Uuid, String, String)>(
                    "SELECT id, nom, COALESCE(prenom, '') FROM ent_personne WHERE etablissement_id = $1 \
                      AND fusionnee_dans IS NULL AND eleve_id IS NULL AND lower(nom) = lower($2) \
                      AND lower(COALESCE(prenom, '')) = lower($3) ORDER BY id LIMIT 5",
                )
                .bind(etab)
                .bind(&d.nom)
                .bind(&d.prenom)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?
                .into_iter()
                .map(|(personne_id, nom, prenom)| FicheProcheDto { personne_id, nom, prenom })
                .collect();
            }
            sortie.push(d);
        }
        tx.commit().await.map_err(db)?;
        Ok(sortie)
    }

    /// Valide ou refuse une demande (`remise.gerer`). Jamais au profit d'une personne visée par une interdiction.
    pub async fn decider_procuration_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ProcurationDecisionDto,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RemiseGerer)
            .await?;
        let eleve = self.eleve_du_geste(etab, "ent_procuration", id).await?;
        self.remise_eleve_visible(etab, actor, role, eleve).await?;
        self.exiger_pas_de_conflit(etab, actor, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = jour_etab(&mut tx, etab, maintenant).await?;
        let (nom, prenom, telephone, du, au, droits, demandeur, demandeur_user, statut): (
            String, String, Option<String>, NaiveDate, NaiveDate, Vec<String>, Uuid, Uuid, String,
        ) = sqlx::query_as(
            "SELECT nom, prenom, telephone, du, au, droits, demande_par_personne_id, demande_par_user_id, statut \
               FROM ent_procuration WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if statut != "demandee" {
            return Err(EntDbError::ConflitDossier("cette demande est déjà traitée"));
        }
        if !b.accepter {
            let motif = b
                .motif
                .as_deref()
                .map(str::trim)
                .filter(|m| !m.is_empty() && m.chars().count() <= 300);
            let Some(motif) = motif else {
                return Err(refus("motif du refus obligatoire (300 caractères au plus)"));
            };
            sqlx::query(
                "UPDATE ent_procuration SET statut = 'refusee', decide_par = $3, decide_le = $4, refus_motif = $5 \
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(maintenant)
            .bind(motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            journal_tx(
                &mut tx,
                etab,
                Some(eleve),
                "procuration_refusee",
                "Procuration refusée",
                json!({ "procuration_id": id }),
                false,
                actor,
            )
            .await?;
            tx.commit().await.map_err(db)?;
            return Ok(());
        }
        if au < jour {
            return Err(refus("la période demandée est terminée"));
        }
        // Le demandeur doit toujours être titulaire au moment de la décision.
        let titulaire = titulaire_libre_tx(
            &mut tx,
            etab,
            QuiTitulaire::Personne(demandeur),
            eleve,
            jour,
        )
        .await?;
        if titulaire.is_none_or(|sorties| !sorties && droits.iter().any(|d| d == "remise")) {
            return Err(refus(
                "le demandeur n'a plus le droit d'accorder cette procuration",
            ));
        }
        if b.personne_id == Some(demandeur) {
            return Err(refus("un titulaire ne se donne pas procuration à lui-même"));
        }
        if let Some(p) = b.personne_id {
            let fiche: Option<(Uuid,)> = sqlx::query_as(
                "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND id = $2 AND fusionnee_dans IS NULL \
                  AND eleve_id IS NULL",
            )
            .bind(etab)
            .bind(p)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if fiche.is_none() {
                return Err(DomainError::NotFound.into());
            }
        }
        if procuration_interdite_tx(&mut tx, etab, eleve, b.personne_id, &nom, &prenom, du).await? {
            return Err(refus(
                "impossible : une interdiction vise cette personne, prévenir la direction",
            ));
        }
        let personne = match b.personne_id {
            Some(p) => p,
            None => {
                let s = PersonneSaisie {
                    nom,
                    prenom: Some(prenom),
                    telephone,
                    ..Default::default()
                }
                .normaliser()?;
                creer_personne_tx(&mut tx, etab, &s, SourceLien::Saisie, actor).await?
            }
        };
        sqlx::query(
            "UPDATE ent_procuration SET statut = 'active', personne_id = $3, decide_par = $4, decide_le = $5 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(personne)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journal_tx(
            &mut tx,
            etab,
            Some(eleve),
            "procuration_accordee",
            "Procuration accordée",
            json!({ "procuration_id": id }),
            false,
            actor,
        )
        .await?;
        let evt = publier(
            &mut tx,
            etab,
            "lien.procuration_accordee",
            AggregateKind::Eleve,
            eleve,
            Some(eleve),
            json!({ "procuration_id": id }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        prevenir_autres_titulaires(
            &mut tx,
            etab,
            eleve,
            demandeur_user,
            jour,
            evt.id,
            CORPS_ACCORDEE,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Révoque : le titulaire demandeur (les siennes) ou le secrétariat (`remise.gerer`). Effet immédiat.
    pub async fn revoquer_procuration_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let famille = Role::parse(role) == Some(Role::Parent);
        if !famille {
            self.fin_exiger(etab, actor, role, Action::RemiseGerer)
                .await?;
            let eleve = self.eleve_du_geste(etab, "ent_procuration", id).await?;
            self.remise_eleve_visible(etab, actor, role, eleve).await?;
            self.exiger_pas_de_conflit(etab, actor, role, eleve).await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lue: Option<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT eleve_id, demande_par_user_id, statut FROM ent_procuration \
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((eleve, demandeur_user, statut)) = lue.filter(|l| !famille || l.1 == actor) else {
            return Err(DomainError::NotFound.into());
        };
        if statut != "demandee" && statut != "active" {
            return Err(EntDbError::ConflitDossier(
                "cette procuration n'est plus en cours",
            ));
        }
        sqlx::query(
            "UPDATE ent_procuration SET statut = 'revoquee', revoque_par = $3, revoque_le = $4 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journal_tx(
            &mut tx,
            etab,
            Some(eleve),
            "procuration_revoquee",
            "Procuration révoquée",
            json!({ "procuration_id": id }),
            false,
            actor,
        )
        .await?;
        if statut == "active" {
            let jour = jour_etab(&mut tx, etab, maintenant).await?;
            let evt = publier(
                &mut tx,
                etab,
                "lien.procuration_revoquee",
                AggregateKind::Eleve,
                eleve,
                Some(eleve),
                json!({ "procuration_id": id }),
                Some(actor),
                Causalite::default(),
            )
            .await?;
            prevenir_autres_titulaires(
                &mut tx,
                etab,
                eleve,
                demandeur_user,
                jour,
                evt.id,
                CORPS_REVOQUEE,
                maintenant,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ───────────────────────── Carte de retrait ─────────────────────────

    /// Personnes à qui émettre une carte, et cartes déjà émises (`remise.gerer`).
    pub async fn cartes_retrait_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<CartesEleveDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RemiseGerer)
            .await?;
        let liste = self
            .personnes_autorisees_sans_droit(etab, actor, role, eleve, maintenant)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cartes: Vec<(Uuid, Uuid, String, String, DateTime<Utc>, NaiveDate, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT c.id, c.personne_id, p.nom, COALESCE(p.prenom, ''), c.emise_le, c.expire_le, c.revoquee_le \
               FROM ent_carte_retrait c \
               JOIN ent_personne p ON p.etablissement_id = c.etablissement_id AND p.id = c.personne_id \
              WHERE c.etablissement_id = $1 AND c.eleve_id = $2 ORDER BY c.emise_le DESC LIMIT 100",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(CartesEleveDto {
            eleve_id: eleve,
            eligibles: liste
                .autorisees
                .into_iter()
                .map(|p| CarteEligibleDto {
                    personne_id: p.personne_id,
                    nom: p.nom,
                    prenom: p.prenom,
                    relation: p.relation,
                })
                .collect(),
            cartes: cartes
                .into_iter()
                .map(
                    |(id, personne_id, nom, prenom, emise_le, expire_le, revoquee_le)| {
                        CarteRetraitDto {
                            id,
                            personne_id,
                            nom,
                            prenom,
                            emise_le,
                            expire_le,
                            revoquee_le,
                        }
                    },
                )
                .collect(),
        })
    }

    /// Émet une carte (l'ancienne du même couple est révoquée). Seul retour qui porte le code.
    pub async fn emettre_carte_retrait_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
        b: &CarteEmissionDto,
        maintenant: DateTime<Utc>,
    ) -> Result<CarteEmiseDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RemiseGerer)
            .await?;
        self.remise_eleve_visible(etab, actor, role, eleve).await?;
        self.exiger_pas_de_conflit(etab, actor, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = jour_etab(&mut tx, etab, maintenant).await?;
        let (verdict, _) = remise_sql_tx(&mut tx, etab, eleve, b.personne_id, jour, false).await?;
        if verdict != "autorisee" {
            return Err(refus(
                "cette personne n'est pas autorisée à prendre l'élève",
            ));
        }
        let max = jour.checked_add_months(Months::new(12)).unwrap_or(jour);
        let expire = b.expire_le.unwrap_or(max);
        if expire < jour || expire > max {
            return Err(refus("la carte vaut au plus un an à partir d'aujourd'hui"));
        }
        let (personne, enfant): (String, String) = sqlx::query_as(
            "SELECT btrim(COALESCE(p.prenom, '') || ' ' || p.nom), btrim(e.prenom || ' ' || e.nom) \
               FROM ent_personne p, ent_eleve e WHERE p.etablissement_id = $1 AND p.id = $2 \
                AND e.etablissement_id = $1 AND e.id = $3",
        )
        .bind(etab)
        .bind(b.personne_id)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_carte_retrait SET revoquee_le = $4, revoquee_par = $5 \
              WHERE etablissement_id = $1 AND eleve_id = $2 AND personne_id = $3 AND revoquee_le IS NULL",
        )
        .bind(etab)
        .bind(eleve)
        .bind(b.personne_id)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let code = generer_code_carte();
        let canonique =
            normaliser_code_carte(&code).ok_or_else(|| refus("code de carte illisible"))?;
        let qr = matrice_qr(&code)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_carte_retrait (id, etablissement_id, eleve_id, personne_id, empreinte, emise_par, \
               emise_le, expire_le) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(b.personne_id)
        .bind(empreinte_code(&canonique))
        .bind(actor)
        .bind(maintenant)
        .bind(expire)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journal_tx(
            &mut tx,
            etab,
            Some(eleve),
            "carte_retrait_emise",
            "Carte de retrait émise",
            json!({ "carte_id": id }),
            false,
            actor,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            "eleve.carte_retrait_emise",
            AggregateKind::Eleve,
            eleve,
            Some(eleve),
            json!({ "carte_id": id }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(CarteEmiseDto {
            id,
            code,
            qr,
            expire_le: expire,
            eleve: enfant,
            personne,
        })
    }

    pub async fn revoquer_carte_retrait_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RemiseGerer)
            .await?;
        let eleve = self.eleve_du_geste(etab, "ent_carte_retrait", id).await?;
        self.remise_eleve_visible(etab, actor, role, eleve).await?;
        self.exiger_pas_de_conflit(etab, actor, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lue: Option<(Uuid,)> = sqlx::query_as(
            "UPDATE ent_carte_retrait SET revoquee_le = $3, revoquee_par = $4 \
              WHERE etablissement_id = $1 AND id = $2 AND revoquee_le IS NULL RETURNING eleve_id",
        )
        .bind(etab)
        .bind(id)
        .bind(maintenant)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((eleve,)) = lue else {
            return Err(DomainError::NotFound.into());
        };
        journal_tx(
            &mut tx,
            etab,
            Some(eleve),
            "carte_retrait_revoquee",
            "Carte de retrait révoquée",
            json!({ "carte_id": id }),
            false,
            actor,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            "eleve.carte_retrait_revoquee",
            AggregateKind::Eleve,
            eleve,
            Some(eleve),
            json!({ "carte_id": id }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Accueil : le code saisi ou scanné montre l'élève, la personne, le verdict et le statut du jour.
    /// Une carte inconnue, expirée ou révoquée donne la même réponse. N'enregistre pas de remise.
    pub async fn verifier_carte_retrait_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        code: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<CarteVerifieeDto, EntDbError> {
        const INCONNUE: &str =
            "carte inconnue, expirée ou révoquée : ne pas remettre l'élève sur cette carte";
        self.fin_exiger(etab, actor, role, Action::AccueilRemise)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = jour_etab(&mut tx, etab, maintenant).await?;
        let carte: Option<(Uuid, Uuid)> = match normaliser_code_carte(code) {
            None => None,
            Some(c) => sqlx::query_as(
                "SELECT eleve_id, personne_id FROM ent_carte_retrait \
                  WHERE etablissement_id = $1 AND empreinte = $2 AND revoquee_le IS NULL AND expire_le >= $3",
            )
            .bind(etab)
            .bind(empreinte_code(&c))
            .bind(jour)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?,
        };
        tx.commit().await.map_err(db)?;
        let Some((eleve, personne)) = carte else {
            self.tracer_acces_sensible(
                etab,
                actor,
                role,
                None,
                "accueil",
                "carte_retrait_inconnue",
                "Carte de retrait refusée",
            )
            .await?;
            return Err(refus(INCONNUE));
        };
        self.remise_eleve_visible(etab, actor, role, eleve).await?;
        self.tracer_acces_sensible(
            etab,
            actor,
            role,
            Some(eleve),
            "accueil",
            "carte_retrait_verifiee",
            "Carte de retrait vérifiée",
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve_nom, eleve_prenom, classe, personne_nom, personne_prenom): (String, String, Option<String>, String, String) =
            sqlx::query_as(
                "SELECT e.nom, e.prenom, e.classe, p.nom, COALESCE(p.prenom, '') FROM ent_eleve e, ent_personne p \
                  WHERE e.etablissement_id = $1 AND e.id = $2 AND p.etablissement_id = $1 AND p.id = $3",
            )
            .bind(etab)
            .bind(eleve)
            .bind(personne)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let (verdict, relation) =
            remise_sql_tx(&mut tx, etab, eleve, personne, jour, false).await?;
        let situations: Vec<(String, Option<chrono::NaiveTime>, Option<String>)> = sqlx::query_as(
            "SELECT nature, heure_arrivee_prevue, lieu_code FROM ent_asd_situation \
              WHERE etablissement_id = $1 AND eleve_id = $2 AND etat = 'active' AND debut_jour <= $3 AND fin_jour >= $3 \
              ORDER BY debut_jour, cree_le",
        )
        .bind(etab)
        .bind(eleve)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let (absent,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_appel_ligne l \
               JOIN ent_appel a ON a.etablissement_id = l.etablissement_id AND a.id = l.appel_id \
              WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.etat = 'absent' AND a.jour = $3 \
                AND a.etat <> 'neutralise' AND (a.heure_debut IS NULL OR a.heure_debut < TIME '12:00'))",
        )
        .bind(etab)
        .bind(eleve)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let s = crate::synthese_accueil(eleve, &situations, absent);
        Ok(CarteVerifieeDto {
            eleve_id: eleve,
            eleve_nom,
            eleve_prenom,
            classe,
            personne_id: personne,
            personne_nom,
            personne_prenom,
            relation,
            verdict,
            absent_ce_matin: s.absent_ce_matin,
            en_sortie: s.en_sortie,
            prevenu: s.prevenu,
            acces_interdit: s.acces_interdit,
        })
    }

    // ───────────────────────── Fiche de secours ─────────────────────────

    /// ADM-91 : PDF du jour (`remise.lire` sur l'établissement), nominatif, journalisé avant d'être rendu.
    pub async fn fiche_secours_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<u8>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RemiseLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = jour_etab(&mut tx, etab, maintenant).await?;
        let eleves: Vec<(Uuid, String, String, String)> = sqlx::query_as(
            "SELECT id, nom, prenom, COALESCE(classe, '') FROM ent_eleve \
              WHERE etablissement_id = $1 AND status = 'actif' AND fusionne_dans IS NULL \
              ORDER BY COALESCE(classe, ''), nom, prenom, id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let ids: Vec<Uuid> = eleves.iter().map(|e| e.0).collect();
        let (_, caches) = self
            .masquer_proteges(etab, actor, role, &ids, "fiche_secours")
            .await?;
        let ids: Vec<Uuid> = ids.into_iter().filter(|i| !caches.contains(i)).collect();
        // La trace précède le document : sans trace, pas de fiche.
        self.tracer_acces_sensible(
            etab,
            actor,
            role,
            None,
            "accueil",
            "fiche_secours",
            "Fiche de secours générée",
        )
        .await?;

        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (locale,): (chrono::NaiveDateTime,) =
            sqlx::query_as("SELECT $1::timestamptz AT TIME ZONE ent_internat_fuseau($2)")
                .bind(maintenant)
                .bind(etab)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        let auteur: String = sqlx::query_scalar::<_, Option<String>>(
            "SELECT display_name FROM ent_user WHERE id = $1",
        )
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .flatten()
        .unwrap_or_else(|| actor.to_string());
        let autorises: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT c.eleve_id, btrim(COALESCE(p.prenom, '') || ' ' || p.nom), COALESCE(r.relation, '') \
               FROM ( \
                 SELECT eleve_id, personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = ANY($2) \
                    AND personne_id IS NOT NULL AND suspendu_le IS NULL \
                 UNION SELECT eleve_id, personne_id FROM ent_eleve_contact_urgence WHERE etablissement_id = $1 \
                    AND eleve_id = ANY($2) AND peut_recuperer AND statut = 'valide' \
                 UNION SELECT eleve_id, personne_id FROM ent_internat_tiers_autorise WHERE etablissement_id = $1 \
                    AND eleve_id = ANY($2) AND statut = 'actif' \
                 UNION SELECT eleve_id, personne_id FROM ent_procuration WHERE etablissement_id = $1 \
                    AND eleve_id = ANY($2) AND statut = 'active' AND personne_id IS NOT NULL) c \
               JOIN ent_personne p ON p.etablissement_id = $1 AND p.id = c.personne_id \
              CROSS JOIN LATERAL ent_internat_remise($1, c.eleve_id, c.personne_id, $3, false) r \
              WHERE r.code = 'autorisee' ORDER BY p.nom, p.prenom, p.id",
        )
        .bind(etab)
        .bind(&ids)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let interdits: Vec<(Uuid, Option<Uuid>, String, String)> = sqlx::query_as(
            "SELECT i.eleve_id, i.personne_id, \
                    COALESCE(btrim(COALESCE(p.prenom, '') || ' ' || p.nom), i.personne_libelle, ''), i.consigne \
               FROM ent_eleve_interdiction i \
               LEFT JOIN ent_personne p ON p.etablissement_id = i.etablissement_id AND p.id = i.personne_id \
              WHERE i.etablissement_id = $1 AND i.eleve_id = ANY($2) AND i.levee_le IS NULL \
                AND i.objet && ARRAY['remise', 'visite', 'contact_eleve']::text[] AND (i.au IS NULL OR i.au >= $3) \
              ORDER BY 3",
        )
        .bind(etab)
        .bind(&ids)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let contacts: Vec<(Uuid, Uuid, String, String, String)> = sqlx::query_as(
            "SELECT c.eleve_id, c.personne_id, btrim(COALESCE(p.prenom, '') || ' ' || p.nom), c.relation, \
                    concat_ws(' / ', p.telephone, p.telephone_2) \
               FROM ( \
                 SELECT id, eleve_id, personne_id, relation, ordre::int AS ordre, created_at AS cree \
                   FROM ent_eleve_contact_urgence \
                  WHERE etablissement_id = $1 AND eleve_id = ANY($2) AND statut = 'valide' \
                 UNION ALL SELECT id, eleve_id, personne_id, 'procuration : ' || relation, 100, cree_le FROM ent_procuration \
                  WHERE etablissement_id = $1 AND eleve_id = ANY($2) AND statut = 'active' \
                    AND 'recevoir_urgences' = ANY(droits) AND du <= $3 AND au >= $3 \
                    AND GREATEST(ent_internat_personne_visee($1, eleve_id, demande_par_personne_id, $3), \
                          ent_internat_perte_droit($1, eleve_id, ARRAY[demande_par_personne_id], NULL, $3, true)) IS NULL) c \
               JOIN ent_personne p ON p.etablissement_id = $1 AND p.id = c.personne_id AND p.fusionnee_dans IS NULL \
              WHERE NOT EXISTS (SELECT 1 FROM ent_lien_interdictions($1, c.eleve_id, c.id, c.personne_id, c.cree)) \
                AND NOT EXISTS (SELECT 1 FROM ent_eleve_lien l WHERE l.etablissement_id = $1 AND l.eleve_id = c.eleve_id \
                                   AND l.personne_id = c.personne_id AND (l.suspendu_le IS NOT NULL OR l.date_fin < $3)) \
                AND NOT EXISTS (SELECT 1 FROM ent_personne_reserve r WHERE r.etablissement_id = $1 \
                                   AND r.personne_id = c.personne_id AND r.ne_pas_solliciter) \
              ORDER BY c.ordre, p.nom",
        )
        .bind(etab)
        .bind(&ids)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;

        let mut lignes: HashMap<Uuid, BTreeMap<u8, Vec<String>>> = HashMap::new();
        let mut vises: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
        for (e, personne, nom, consigne) in interdits {
            if let Some(p) = personne {
                vises.entry(e).or_default().push(p);
            }
            lignes
                .entry(e)
                .or_default()
                .entry(0)
                .or_default()
                .push(format!("NE PAS REMETTRE à {nom} : {consigne}"));
        }
        for (e, nom, relation) in autorises {
            lignes
                .entry(e)
                .or_default()
                .entry(1)
                .or_default()
                .push(format!("Autorisé : {nom} ({relation})"));
        }
        for (e, personne, nom, relation, tel) in contacts {
            if vises.get(&e).is_some_and(|v| v.contains(&personne)) {
                continue;
            }
            lignes
                .entry(e)
                .or_default()
                .entry(2)
                .or_default()
                .push(format!("Urgence : {nom} ({relation}) {tel}"));
        }

        let date = format!(
            "{:02}/{:02}/{}",
            locale.day(),
            locale.month(),
            locale.year()
        );
        let heure = format!("{:02}:{:02}", locale.hour(), locale.minute());
        let mut d = ent_pdf::Document::new(ent_pdf::Meta {
            titre: format!("Fiche de secours du {date}"),
            auteur: auteur.clone(),
            creation: None,
        })
        .avec_en_tete(&format!("Fiche de secours du {date}, générée à {heure} par {auteur}"))
        .avec_pied(&format!(
            "Confidentiel. Exemplaire de {auteur}, généré le {date} à {heure}. Valable ce jour seulement : détruire ce soir."
        ));
        d.titre(&format!("Fiche de secours du {date}"));
        d.paragraphe(
            "Tous les élèves inscrits, présents ou non. Les dossiers à accès restreint n'y figurent pas. \
             En cas de doute, ne pas remettre l'élève et prévenir la direction.",
        );
        for (id, nom, prenom, classe) in eleves.iter().filter(|e| !caches.contains(&e.0)) {
            d.espace(6.0);
            d.sous_titre(&format!("{nom} {prenom} — {classe}"));
            match lignes.get(id) {
                None => d.paragraphe("Aucune personne enregistrée."),
                Some(blocs) => blocs.values().flatten().for_each(|l| d.paragraphe(l)),
            }
        }
        Ok(d.octets())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_de_carte_aleatoire_et_normalise() {
        let a = generer_code_carte();
        assert_ne!(a, generer_code_carte());
        assert_eq!(a.len(), 23);
        let c = normaliser_code_carte(&a.to_lowercase()).unwrap();
        assert_eq!(c.len(), LONGUEUR_CODE_CARTE);
        assert_eq!(empreinte_code(&c).len(), 64);
        assert!(normaliser_code_carte("abc").is_none());
        assert!(!matrice_qr(&a).unwrap().is_empty());
    }

    #[test]
    fn un_nom_vise_est_reconnu_sans_confondre_la_fratrie() {
        assert!(nom_vise("M. Jean-Noël DUPRÉ (oncle)", "Dupre", "Jean Noël"));
        assert!(!nom_vise("Marie Dupré", "Dupré", "Paul"));
        assert!(!nom_vise("", "Dupré", "Paul"));
    }
}
