//! Socle 21, lot V15 « secrétariat des bulletins » (EVA-244 à EVA-255, migrations 717 et 718).
//!
//! - **Destinataires** (R-V47) : calculés à la publication et figés avec la version publiée
//!   ([`figer_destinataires`], appelé dans la transaction de publication). Un responsable est retenu si son lien est
//!   actif, sa fiche non absorbée, son lien ouvre les notes (`peut_voir_notes`, valeur prudente tant que le droit
//!   `recevoir_bulletins` n'existe pas, D-069), et si aucune **restriction** ne le vise : interdiction de
//!   communication, ordonnance de protection quel que soit son objet (établissement caché, CE-73), gel du sujet.
//!   Canal : l'ENT pour un compte parent, le papier pour une personne sans compte dont l'adresse est lisible (une adresse
//!   protégée n'est jamais dans `ent_personne.adresse`).
//! - **Lecture famille** : un responsable sous restriction ne lit plus aucun bulletin, même si son lien ouvre encore les
//!   notes ; un ancien élève lit ses bulletins un an après son départ, puis plus (Q-EV22, EVA-253).
//! - **Contrôle avant publication** (EVA-246) : bloquants (bulletin absent, sans moyenne, aucun destinataire,
//!   destinataire sans canal, restriction qui ne vise aucune personne identifiée) et avertissements (appréciation vide,
//!   texte trop long, prénom d'un autre élève de la classe). Jamais de motif de protection, jamais le texte d'une
//!   appréciation.
//! - **Publication programmée** (EVA-247) : un contrôle sans bloquant et postérieur à la dernière génération ; à
//!   l'heure, le droit de l'auteur, l'état de la période et la fraîcheur du contrôle sont relus.
//! - **Lot d'impression** (EVA-248, EVA-249) : destinataires papier figés, relus à l'impression (R-V39) ; une enveloppe
//!   par personne, ou par foyer à la même adresse ; jamais deux foyers dans une enveloppe (R-27) ; fratrie regroupée.
//! - **Duplicata** (EVA-251), **guichet** (EVA-244), **archives** (EVA-252), **registre annuel** (EVA-254), **dossier de
//!   transfert** (EVA-255) : chaque production relit les droits du demandeur à l'instant ; au tiers, l'état civil
//!   (R-V36) et jamais de rubrique « accompagnements » (R-V37).
//!
//! Droits (D-069, valeur prudente) : le **secrétariat** (contrôle, lots, duplicata, guichet, archives, registre,
//! transfert) exige `bulletins.publier` ou `livrets.exporter` (le secrétariat a le second) ; la **programmation**
//! exige `bulletins.publier` (direction). Un droit fin `bulletins.secretariat` reste à créer.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use ent_auth::{Action, Role};
use ent_object::ObjectStore;
use ent_pdf::{Align, Colonne, Document, Ligne, Meta, Tableau};
use ent_types::evaluations::{BulletinContenuDto, PublierBulletinsBody};
use ent_types::evaluations_v15::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::evaluations::{conflit, db, introuvable, refus, statut_periode_classe_tx, statut_periode_tx, texte_borne};
use crate::evaluations_bulletin::rendre_bulletin_pdf_mention;
use crate::ntf::contrat::DroitRequis;
use crate::ntf::destinataires::{exclusion, personnes_de_l_eleve, sujet_gele};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use domain_eleve::NotePeriodeStatut;

/// Bandeau unique du guichet : la même conduite pour toute restriction, sans fondement ni motif (EVA-244).
pub const BANDEAU_RESTRICTION: &str =
    "Restriction en vigueur : ne rien remettre ni communiquer à cette personne ; voir la direction.";
/// Longueur au-delà de laquelle une appréciation risque d'être tronquée à l'impression.
pub const APPRECIATION_MAX: usize = 600;

fn empreinte(octets: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(octets).iter().map(|b| format!("{b:02x}")).collect()
}

/// `14500` en « 14,5 ».
fn milliemes_fr(v: i64) -> String {
    let t = format!("{:.3}", v as f64 / 1000.0);
    t.trim_end_matches('0')
        .trim_end_matches('.')
        .replace('.', ",")
}

/// Nombre de pages d'un PDF produit par `ent-pdf` (objets `/Type /Page`, hors `/Pages`).
pub(crate) fn pages_pdf(octets: &[u8]) -> u32 {
    let motif = b"/Type /Page";
    let mut n = 0u32;
    let mut i = 0usize;
    while i + motif.len() <= octets.len() {
        if &octets[i..i + motif.len()] == motif {
            if octets.get(i + motif.len()) != Some(&b's') {
                n += 1;
            }
            i += motif.len();
        } else {
            i += 1;
        }
    }
    n
}

/// `mot` apparaît-il dans `texte` comme mot entier (insensible à la casse) ? Sert à repérer le prénom d'un autre élève.
pub(crate) fn contient_mot(texte: &str, mot: &str) -> bool {
    let mot = mot.trim().to_lowercase();
    if mot.chars().count() < 3 {
        return false;
    }
    let texte = texte.to_lowercase();
    let est_lettre = |c: char| c.is_alphanumeric();
    let mut debut = 0usize;
    while let Some(pos) = texte[debut..].find(&mot) {
        let a = debut + pos;
        let b = a + mot.len();
        let avant = texte[..a].chars().next_back();
        let apres = texte[b..].chars().next();
        if !avant.is_some_and(est_lettre) && !apres.is_some_and(est_lettre) {
            return true;
        }
        debut = a + mot.chars().next().map(|c| c.len_utf8()).unwrap_or(1);
    }
    false
}

/// Adresse normalisée (clé de regroupement des enveloppes).
pub(crate) fn adresse_normalisee(a: &str) -> String {
    a.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

pub(crate) fn libelle_code(code: &str) -> &'static str {
    match code {
        "bulletin_absent" => "Aucun bulletin généré pour cet élève",
        "sans_moyenne" => "Bulletin sans aucune moyenne",
        "destinataire_sans_canal" => "Un destinataire n'a ni compte ni adresse lisible",
        "aucun_destinataire" => "Aucun destinataire",
        "restriction_non_rattachee" => "Restriction en vigueur qui ne vise aucune personne identifiée : voir la direction",
        "appreciation_vide" => "Appréciation vide",
        "texte_trop_long" => "Appréciation trop longue, risque de texte tronqué",
        "prenom_autre_eleve" => "Une appréciation cite le prénom d'un autre élève de la classe",
        _ => "",
    }
}

// ───────────────────────────── Destinataires (R-V47) ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Dest {
    pub qualite: &'static str,
    pub personne_id: Option<Uuid>,
    pub user_id: Option<Uuid>,
    pub canal: &'static str,
    pub foyer_id: Option<Uuid>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct DestCalc {
    pub retenus: Vec<Dest>,
    /// Responsables retenus sans compte ni adresse lisible.
    pub sans_canal: u32,
    /// Une restriction active vise une personne non identifiée (libellé seul) : rien ne part sans la direction.
    pub restriction_non_rattachee: bool,
    /// Personnes liées écartées pour une restriction (interdiction, ordonnance, gel).
    pub restreintes: HashSet<Uuid>,
    /// Toutes les personnes liées (identifiant, retenue ?).
    pub personnes: Vec<(Uuid, bool)>,
}

/// Personnes visées par une restriction active sur l'élève (directement ou par leur fiche absorbée) et présence d'une
/// restriction sans personne identifiée.
async fn restrictions(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<(HashSet<Uuid>, bool), EntDbError> {
    let lignes: Vec<(Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        "SELECT i.personne_id, p.fusionnee_dans
           FROM ent_eleve_interdiction i
           LEFT JOIN ent_personne p ON p.etablissement_id = i.etablissement_id AND p.id = i.personne_id
          WHERE i.etablissement_id = $1 AND i.eleve_id = $2 AND i.levee_le IS NULL
            AND ('communication' = ANY (i.objet) OR i.fondement = 'ordonnance_protection')
            AND i.du <= ent_aujourdhui_etab(i.etablissement_id, $3)
            AND (i.au IS NULL OR i.au >= ent_aujourdhui_etab(i.etablissement_id, $3))",
    )
    .bind(etab)
    .bind(eleve)
    .bind(maintenant)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut visees = HashSet::new();
    let mut non_rattachee = false;
    for (p, cible) in lignes {
        match p {
            Some(p) => {
                visees.insert(p);
                if let Some(c) = cible {
                    visees.insert(c);
                }
            }
            None => non_rattachee = true,
        }
    }
    // D25 (481) : une interdiction posée par libellé (sans personne) vise tout lien de l'élève créé après elle, ou dont la personne porte ce nom (7032), et non
    // confirmé par la direction (`ent_msg_lien_decision`), comme la messagerie (`ent_eleve_lien_communicant`).
    if non_rattachee {
        let d25: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT DISTINCT l.personne_id
               FROM ent_eleve_lien l
               JOIN ent_eleve_interdiction i ON i.etablissement_id = l.etablissement_id AND i.eleve_id = l.eleve_id
              WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.personne_id IS NOT NULL
                AND i.personne_id IS NULL AND i.levee_le IS NULL
                AND ('communication' = ANY (i.objet) OR i.fondement = 'ordonnance_protection')
                AND i.du <= ent_aujourdhui_etab(i.etablissement_id, $3)
                AND (i.au IS NULL OR i.au >= ent_aujourdhui_etab(i.etablissement_id, $3))
                AND (l.created_at >= i.created_at
                     OR ent_libelle_designe(i.personne_libelle, l.etablissement_id, l.personne_id))
                AND NOT EXISTS (SELECT 1 FROM ent_msg_lien_decision v
                                 WHERE v.etablissement_id = l.etablissement_id AND v.lien_id = l.id
                                   AND v.interdiction_id = i.id AND v.decision = 'confirme')",
        )
        .bind(etab)
        .bind(eleve)
        .bind(maintenant)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        visees.extend(d25.into_iter().map(|(x,)| x));
    }
    // Une fiche absorbée par une personne visée est visée aussi.
    if !visees.is_empty() {
        let absorbees: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND fusionnee_dans = ANY($2)",
        )
        .bind(etab)
        .bind(visees.iter().copied().collect::<Vec<_>>())
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        visees.extend(absorbees.into_iter().map(|(x,)| x));
    }
    Ok((visees, non_rattachee))
}

/// Nom montré au secrétariat (tiers) à la place d'un élève en confidentialité renforcée (contre-revue E2 c).
pub(crate) const ELEVE_PROTEGE_NON_NOMME: &str = "Élève à confidentialité renforcée : voir la direction";

/// Refus de publication (directe ou programmée) quand un élève de la classe a une restriction en vigueur qui ne vise
/// aucune personne identifiée (contre-revue E3 b). Le publieur programmé reconnaît ce texte pour clore en
/// `controle_bloquant`.
pub(crate) const BLOQUE_RESTRICTION_NON_RATTACHEE: &str =
    "une restriction en vigueur ne vise aucune personne identifiée (bloquant du contrôle) : la direction doit la rattacher avant la publication ; rien n'a été publié";

/// Codes d'exclusion qui ferment aussi la LECTURE d'un bulletin par le responsable (pas seulement l'envoi).
fn ferme_la_lecture(code: &str) -> bool {
    matches!(
        code,
        exclusion::PERSONNE_FUSIONNEE
            | exclusion::LIEN_SUSPENDU
            | exclusion::LIEN_HORS_DATES
            | exclusion::INTERDICTION
            | exclusion::GEL
    )
}

/// Destinataires d'un bulletin de l'élève, relus à l'instant `maintenant`.
pub(crate) async fn calculer_destinataires(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<DestCalc, EntDbError> {
    let mut out = DestCalc::default();
    let gele = sujet_gele(conn, etab, "eleve", eleve).await.map_err(db)?;
    let lignes = personnes_de_l_eleve(conn, etab, eleve, DroitRequis::Notes, maintenant)
        .await
        .map_err(db)?;
    let (visees, non_rattachee) = restrictions(conn, etab, eleve, maintenant).await?;
    out.restriction_non_rattachee = non_rattachee;
    let ids: Vec<Uuid> = lignes.iter().map(|r| r.ligne.personne_id).collect();
    let adresses: HashMap<Uuid, String> = sqlx::query_as::<_, (Uuid, Option<String>)>(
        "SELECT id, adresse FROM ent_personne WHERE etablissement_id = $1 AND id = ANY($2)",
    )
    .bind(etab)
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?
    .into_iter()
    .filter_map(|(id, a)| a.filter(|a| !a.trim().is_empty()).map(|a| (id, a)))
    .collect();
    let mut vus = HashSet::new();
    for r in &lignes {
        let l = &r.ligne;
        if !vus.insert(l.personne_id) {
            continue;
        }
        let restreinte = gele || visees.contains(&l.personne_id) || r.exclusion == Some(exclusion::INTERDICTION);
        if restreinte {
            out.restreintes.insert(l.personne_id);
        }
        // « Aucune coordonnée » vise les envois numériques : une personne sans compte reste destinataire du papier.
        // « Ne pas solliciter » vise les envois qui ouvrent un contact ; le bulletin est une information due (R-25, R-27).
        let eligible = !restreinte
            && matches!(
                r.exclusion,
                None | Some(exclusion::AUCUNE_COORDONNEE) | Some(exclusion::NE_PAS_SOLLICITER)
            );
        out.personnes.push((l.personne_id, eligible));
        if !eligible {
            continue;
        }
        let canal = if l.compte_id.is_some() && l.membre_parent {
            "ent"
        } else if adresses.contains_key(&l.personne_id) {
            "papier"
        } else {
            out.sans_canal += 1;
            continue;
        };
        out.retenus.push(Dest {
            qualite: "responsable",
            personne_id: Some(l.personne_id),
            user_id: l.compte_id.filter(|_| canal == "ent"),
            canal,
            foyer_id: l.foyer_id,
        });
    }
    if !gele {
        let comptes: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT user_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        for (u,) in comptes {
            out.retenus.push(Dest { qualite: "eleve", personne_id: None, user_id: Some(u), canal: "ent", foyer_id: None });
        }
    }
    Ok(out)
}

/// Fige les destinataires d'une version publiée (dans la transaction de publication).
pub(crate) async fn figer_destinataires(
    conn: &mut PgConnection,
    etab: Uuid,
    bulletin_id: Uuid,
    eleve: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<u32, EntDbError> {
    let calc = calculer_destinataires(conn, etab, eleve, maintenant).await?;
    let mut n = 0;
    for d in calc.retenus {
        let r = sqlx::query(
            "INSERT INTO eva_v15_destinataire (id, etablissement_id, bulletin_id, eleve_id, qualite, personne_id, user_id,
                                               canal, fige_le)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) ON CONFLICT DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(bulletin_id)
        .bind(eleve)
        .bind(d.qualite)
        .bind(d.personne_id)
        .bind(d.user_id)
        .bind(d.canal)
        .bind(maintenant)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        n += r.rows_affected() as u32;
    }
    Ok(n)
}

/// La famille (responsable ou élève) peut-elle encore lire les bulletins de l'élève ? Complète `notes.lire` :
/// un responsable sous restriction ne lit rien ; un ancien élève lit ses bulletins un an après son départ.
pub(crate) async fn famille_peut_lire_bulletins(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    role: Role,
    eleve: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<bool, EntDbError> {
    match role {
        Role::Parent => {
            if sujet_gele(conn, etab, "eleve", eleve).await.map_err(db)? {
                return Ok(false);
            }
            let lignes = personnes_de_l_eleve(conn, etab, eleve, DroitRequis::Notes, maintenant)
                .await
                .map_err(db)?;
            let miennes: Vec<_> = lignes.iter().filter(|r| r.ligne.compte_id == Some(acteur)).collect();
            if miennes.is_empty() {
                // Lien sans fiche de personne (modèle historique) : `notes.lire` a déjà tranché.
                return Ok(true);
            }
            let (visees, _) = restrictions(conn, etab, eleve, maintenant).await?;
            Ok(miennes.iter().any(|r| {
                !visees.contains(&r.ligne.personne_id) && !r.exclusion.is_some_and(ferme_la_lecture)
            }))
        }
        Role::Eleve => {
            let row: Option<(Option<NaiveDate>, NaiveDate)> = sqlx::query_as(
                "SELECT date_sortie, ent_aujourdhui_etab(etablissement_id, $3) FROM ent_eleve
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(eleve)
            .bind(maintenant)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
            Ok(match row {
                Some((Some(sortie), jour)) => ancien_eleve_dans_le_delai(sortie, jour),
                Some((None, _)) => true,
                None => false,
            })
        }
        _ => Ok(true),
    }
}

/// Un ancien élève lit son coffre de bulletins jusqu'au même jour de l'année suivante inclus (Q-EV22).
pub(crate) fn ancien_eleve_dans_le_delai(sortie: NaiveDate, jour: NaiveDate) -> bool {
    let limite = sortie
        .with_year(sortie.year() + 1)
        .unwrap_or_else(|| sortie + Duration::days(365));
    jour <= limite
}

// ───────────────────────────── Service ─────────────────────────────

#[derive(Debug, Clone)]
struct BulletinCourant {
    id: Uuid,
    eleve_id: Uuid,
    version: i32,
    contenu: serde_json::Value,
    storage_key: String,
}

impl PgEnt {
    /// Bulletins de l'élève fermés à cette famille (responsable sous restriction, ancien élève au-delà d'un an) : sert
    /// au dossier documentaire, qui sert le même PDF que `/bulletins/*`.
    pub(crate) async fn v15_bulletins_fermes_a_la_famille(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: Role,
        eleve: Uuid,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        Ok(!famille_peut_lire_bulletins(&mut tx, etab, acteur, role, eleve, Utc::now()).await?)
    }

    pub(crate) async fn v15_exiger_secretariat(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        Self::exiger_staff(role)?;
        if self.a_action_etablissement(etab, acteur, role, Action::BulletinsPublier).await?
            || self.a_action_etablissement(etab, acteur, role, Action::LivretsExporter).await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    async fn v15_exiger_action(&self, etab: Uuid, acteur: Uuid, role: &str, action: Action) -> Result<(), EntDbError> {
        if self.a_action_etablissement(etab, acteur, role, action).await? {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    async fn v15_exiger_publier(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        Self::exiger_staff(role)?;
        if self.a_action_etablissement(etab, acteur, role, Action::BulletinsPublier).await? {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    async fn v15_classe_existe(&self, etab: Uuid, classe_id: Uuid) -> Result<String, EntDbError> {
        let row: Option<(String,)> =
            sqlx::query_as("SELECT libelle FROM ent_classe WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(classe_id)
                .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await?)
                .await
                .map_err(db)?;
        row.map(|(n,)| n).ok_or_else(introuvable)
    }

    /// Dernière version de chaque élève de la liste pour la période (générée de préférence, sinon publiée).
    async fn v15_bulletins_courants(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        periode_id: Uuid,
        eleves: &[Uuid],
        statuts: &[&str],
    ) -> Result<HashMap<Uuid, BulletinCourant>, EntDbError> {
        let statuts: Vec<String> = statuts.iter().map(|s| s.to_string()).collect();
        let rows: Vec<(Uuid, Uuid, i32, serde_json::Value, String)> = sqlx::query_as(
            "SELECT id, eleve_id, version, contenu, storage_key FROM ent_bulletin
              WHERE etablissement_id = $1 AND periode_id = $2 AND eleve_id = ANY($3) AND statut = ANY($4)
              ORDER BY eleve_id, version DESC",
        )
        .bind(etab)
        .bind(periode_id)
        .bind(eleves)
        .bind(&statuts)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let mut out = HashMap::new();
        for (id, eleve_id, version, contenu, storage_key) in rows {
            out.entry(eleve_id).or_insert(BulletinCourant { id, eleve_id, version, contenu, storage_key });
        }
        Ok(out)
    }

    // ── EVA-246 : contrôle avant publication ──

    pub async fn eva_v15_controler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        body: &ControlerBulletinsBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ControleBulletinsDto, EntDbError> {
        self.v15_exiger_secretariat(etab, acteur, role).await?;
        self.v15_classe_existe(etab, body.classe_id).await?;
        let periode = self.eva_periode(etab, body.periode_id).await?;
        let effectif = self
            .eva_effectif(etab, Some(body.classe_id), None, periode.date_debut, periode.date_fin)
            .await?;
        let ids: Vec<Uuid> = effectif.iter().map(|e| e.0).collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let courants = self
            .v15_bulletins_courants(&mut tx, etab, body.periode_id, &ids, &["genere", "publie"])
            .await?;
        let mut lignes: Vec<(Uuid, &'static str, &'static str, Option<String>)> = Vec::new();
        for (eleve, _nom, prenom_self) in &effectif {
            let bloq = |code: &'static str, d: Option<String>| (*eleve, "bloquant", code, d);
            let avert = |code: &'static str, d: Option<String>| (*eleve, "avertissement", code, d);
            match courants.get(eleve) {
                None => lignes.push(bloq("bulletin_absent", None)),
                Some(b) => {
                    let c: BulletinContenuDto =
                        serde_json::from_value(b.contenu.clone()).map_err(|_| refus("bulletin illisible"))?;
                    if c.moyenne_generale.is_none() && c.lignes.iter().all(|l| l.moyenne.is_none()) {
                        lignes.push(bloq("sans_moyenne", None));
                    }
                    let mut textes: Vec<(String, &str)> = Vec::new();
                    for l in &c.lignes {
                        match l.appreciation.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
                            None => lignes.push(avert("appreciation_vide", Some(l.matiere.clone()))),
                            Some(a) => textes.push((l.matiere.clone(), a)),
                        }
                    }
                    if let Some(a) = c.appreciation_generale.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
                        textes.push(("Appréciation générale".into(), a));
                    }
                    for (matiere, a) in &textes {
                        if a.chars().count() > APPRECIATION_MAX {
                            lignes.push(avert("texte_trop_long", Some(matiere.clone())));
                        }
                        let autre = effectif.iter().any(|(e2, _, p2)| {
                            e2 != eleve && !p2.eq_ignore_ascii_case(prenom_self) && contient_mot(a, p2)
                        });
                        if autre {
                            lignes.push(avert("prenom_autre_eleve", Some(matiere.clone())));
                        }
                    }
                }
            }
            let dest = calculer_destinataires(&mut tx, etab, *eleve, maintenant).await?;
            if dest.restriction_non_rattachee {
                lignes.push(bloq("restriction_non_rattachee", None));
            }
            if dest.sans_canal > 0 {
                lignes.push(bloq("destinataire_sans_canal", Some(format!("{} responsable(s)", dest.sans_canal))));
            }
            if dest.retenus.is_empty() {
                lignes.push(bloq("aucun_destinataire", None));
            }
        }
        let id = Uuid::new_v4();
        let nb_b = lignes.iter().filter(|l| l.1 == "bloquant").count() as i32;
        let nb_a = lignes.len() as i32 - nb_b;
        let (realise_le,): (DateTime<Utc>,) = sqlx::query_as(
            "INSERT INTO eva_v15_controle (id, etablissement_id, classe_id, periode_id, nb_eleves, nb_bloquants,
                                           nb_avertissements, realise_par, realise_le)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING realise_le",
        )
        .bind(id)
        .bind(etab)
        .bind(body.classe_id)
        .bind(body.periode_id)
        .bind(effectif.len() as i32)
        .bind(nb_b)
        .bind(nb_a)
        .bind(acteur)
        .bind(maintenant)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        for (eleve, gravite, code, detail) in &lignes {
            sqlx::query(
                "INSERT INTO eva_v15_controle_ligne (id, etablissement_id, controle_id, eleve_id, gravite, code, detail)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(eleve)
            .bind(gravite)
            .bind(code)
            .bind(detail.as_deref().map(|d| d.chars().take(200).collect::<String>()))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        // Contre-revue E2 (c), défaut prudent (D-069) : pour un tiers (secrétariat sans le groupe « sensible »), un élève
        // en confidentialité renforcée est compté, jamais nommé ; son bulletin relève de la direction.
        let profil = self.profil_champs(etab, acteur, role).await?;
        let caches = self.proteges_caches(etab, role, &profil, &ids).await?;
        let noms: HashMap<Uuid, (String, String)> =
            effectif.iter().map(|(e, n, p)| (*e, (n.clone(), p.clone()))).collect();
        Ok(ControleBulletinsDto {
            id,
            classe_id: body.classe_id,
            periode_id: body.periode_id,
            nb_eleves: effectif.len() as u32,
            nb_bloquants: nb_b as u32,
            nb_avertissements: nb_a as u32,
            realise_le,
            lignes: lignes
                .into_iter()
                .map(|(e, g, c, d)| {
                    if caches.contains(&e) {
                        return LigneControleDto {
                            eleve_id: Uuid::nil(),
                            eleve_nom: ELEVE_PROTEGE_NON_NOMME.into(),
                            eleve_prenom: String::new(),
                            gravite: g.into(),
                            code: c.into(),
                            libelle: libelle_code(c).into(),
                            detail: None,
                        };
                    }
                    let (nom, prenom) = noms.get(&e).cloned().unwrap_or_default();
                    LigneControleDto {
                        eleve_id: e,
                        eleve_nom: nom,
                        eleve_prenom: prenom,
                        gravite: g.into(),
                        code: c.into(),
                        libelle: libelle_code(c).into(),
                        detail: d,
                    }
                })
                .collect(),
        })
    }

    // ── EVA-247 : publication programmée ──

    /// Le contrôle est-il encore valable : aucune version générée après lui pour un élève de la classe ?
    async fn v15_controle_frais(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        classe_id: Uuid,
        periode_id: Uuid,
        realise_le: DateTime<Utc>,
    ) -> Result<bool, EntDbError> {
        let periode = self.eva_periode(etab, periode_id).await?;
        let ids: Vec<Uuid> = self
            .eva_effectif(etab, Some(classe_id), None, periode.date_debut, periode.date_fin)
            .await?
            .into_iter()
            .map(|e| e.0)
            .collect();
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_bulletin WHERE etablissement_id = $1 AND periode_id = $2
                AND eleve_id = ANY($3) AND genere_le > $4",
        )
        .bind(etab)
        .bind(periode_id)
        .bind(&ids)
        .bind(realise_le)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        Ok(n == 0)
    }

    pub async fn eva_v15_programmer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        body: &ProgrammerPublicationBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ProgrammationDto, EntDbError> {
        self.v15_exiger_publier(etab, acteur, role).await?;
        if body.publier_a <= maintenant {
            return Err(refus("l'heure de mise en ligne doit être à venir"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c: Option<(Uuid, Uuid, i32, DateTime<Utc>)> = sqlx::query_as(
            "SELECT classe_id, periode_id, nb_bloquants, realise_le FROM eva_v15_controle
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(body.controle_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (classe, periode, bloquants, realise_le) = c.ok_or_else(introuvable)?;
        if classe != body.classe_id || periode != body.periode_id {
            return Err(refus("le contrôle ne porte pas sur cette classe et cette période"));
        }
        // M1 : seul le DERNIER contrôle de la classe et de la période vaut (un contrôle plus récent a pu relever un
        // bloquant).
        let (plus_recent,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM eva_v15_controle
                             WHERE etablissement_id = $1 AND classe_id = $2 AND periode_id = $3 AND id <> $4
                               AND realise_le >= $5)",
        )
        .bind(etab)
        .bind(classe)
        .bind(periode)
        .bind(body.controle_id)
        .bind(realise_le)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if plus_recent {
            return Err(conflit("un contrôle plus récent existe : programmer à partir du dernier contrôle"));
        }
        if bloquants > 0 {
            return Err(conflit("le contrôle a des bloquants : corriger puis contrôler à nouveau"));
        }
        if statut_periode_classe_tx(&mut tx, etab, body.periode_id, body.classe_id).await? != NotePeriodeStatut::Fermee {
            return Err(conflit("période non fermée pour cette classe : aucune publication possible"));
        }
        if !self.v15_controle_frais(&mut tx, etab, body.classe_id, body.periode_id, realise_le).await? {
            return Err(conflit("bulletins régénérés depuis le contrôle : contrôler à nouveau"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO eva_v15_programmation (id, etablissement_id, classe_id, periode_id, controle_id, publier_a,
                                                remise_main_propre_le, programme_par, programme_le)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(body.classe_id)
        .bind(body.periode_id)
        .bind(body.controle_id)
        .bind(body.publier_a)
        .bind(body.remise_main_propre_le)
        .bind(acteur)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => {
                conflit("une publication est déjà programmée pour cette classe et cette période")
            }
            _ => db(e),
        })?;
        tx.commit().await.map_err(db)?;
        self.v15_programmation(etab, id).await
    }

    async fn v15_programmation(&self, etab: Uuid, id: Uuid) -> Result<ProgrammationDto, EntDbError> {
        type P = (Uuid, Uuid, Uuid, DateTime<Utc>, Option<NaiveDate>, String, Option<DateTime<Utc>>, Option<i32>, Option<String>);
        let r: Option<P> = sqlx::query_as(
            "SELECT id, classe_id, periode_id, publier_a, remise_main_propre_le, statut, executee_le, nb_publies, echec_code
               FROM eva_v15_programmation WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await
        .map_err(db)?;
        let r = r.ok_or_else(introuvable)?;
        Ok(ProgrammationDto {
            id: r.0,
            classe_id: r.1,
            periode_id: r.2,
            publier_a: r.3,
            remise_main_propre_le: r.4,
            statut: r.5,
            executee_le: r.6,
            nb_publies: r.7.map(|n| n.max(0) as u32),
            echec_code: r.8,
        })
    }

    pub async fn eva_v15_programmations_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe_id: Uuid,
        periode_id: Uuid,
    ) -> Result<Vec<ProgrammationDto>, EntDbError> {
        self.v15_exiger_secretariat(etab, acteur, role).await?;
        let ids: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM eva_v15_programmation WHERE etablissement_id = $1 AND classe_id = $2 AND periode_id = $3
              ORDER BY programme_le DESC",
        )
        .bind(etab)
        .bind(classe_id)
        .bind(periode_id)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (id,) in ids {
            out.push(self.v15_programmation(etab, id).await?);
        }
        Ok(out)
    }

    pub async fn eva_v15_annuler_programmation_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        programmation_id: Uuid,
        body: &AnnulerProgrammationBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ProgrammationDto, EntDbError> {
        self.v15_exiger_publier(etab, acteur, role).await?;
        let motif = texte_borne(&body.motif, 300)?;
        if motif.chars().count() < 3 {
            return Err(refus("motif obligatoire pour annuler une programmation"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let r = sqlx::query(
            "UPDATE eva_v15_programmation SET statut = 'annulee', annulee_par = $3, annulee_le = $4, annulation_motif = $5
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'programmee'",
        )
        .bind(etab)
        .bind(programmation_id)
        .bind(acteur)
        .bind(maintenant)
        .bind(&motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if r.rows_affected() == 0 {
            self.v15_programmation(etab, programmation_id).await?;
            return Err(conflit("programmation déjà exécutée ou close"));
        }
        self.v15_programmation(etab, programmation_id).await
    }

    async fn v15_clore_programmation(
        &self,
        etab: Uuid,
        id: Uuid,
        echec: Option<&str>,
        nb: u32,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        match echec {
            Some(code) => sqlx::query(
                "UPDATE eva_v15_programmation SET statut = 'echouee', echec_code = $3
                  WHERE etablissement_id = $1 AND id = $2 AND statut = 'programmee'",
            )
            .bind(etab)
            .bind(id)
            .bind(code),
            None => sqlx::query(
                "UPDATE eva_v15_programmation SET statut = 'executee', executee_le = $3, nb_publies = $4
                  WHERE etablissement_id = $1 AND id = $2 AND statut = 'programmee'",
            )
            .bind(etab)
            .bind(id)
            .bind(maintenant)
            .bind(nb as i32),
        }
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Publie ce qui est dû à `maintenant` pour un établissement (publieur programmé). À l'heure : le droit de l'auteur,
    /// l'état de la période et la fraîcheur du contrôle sont relus ; les destinataires sont calculés à la publication.
    pub async fn eva_v15_executer_programmations(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<RapportProgrammationsDto, EntDbError> {
        type Due = (Uuid, Uuid, Uuid, Uuid, DateTime<Utc>);
        let dues: Vec<Due> = sqlx::query_as(
            "SELECT p.id, p.classe_id, p.periode_id, p.programme_par, c.realise_le
               FROM eva_v15_programmation p
               JOIN eva_v15_controle c ON c.etablissement_id = p.etablissement_id AND c.id = p.controle_id
              WHERE p.etablissement_id = $1 AND p.statut = 'programmee' AND p.publier_a <= $2
              ORDER BY p.publier_a, p.id",
        )
        .bind(etab)
        .bind(maintenant)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await
        .map_err(db)?;
        let mut rapport = RapportProgrammationsDto::default();
        for (id, classe_id, periode_id, auteur, realise_le) in dues {
            let roles: Vec<(String,)> = sqlx::query_as(
                "SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 ORDER BY role",
            )
            .bind(etab)
            .bind(auteur)
            .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await?)
            .await
            .map_err(db)?;
            let mut role_ok = None;
            for (r,) in roles {
                if Role::parse(&r).is_some_and(|x| x.is_staff())
                    && self.a_action_etablissement(etab, auteur, &r, Action::BulletinsPublier).await?
                {
                    role_ok = Some(r);
                    break;
                }
            }
            let echec = {
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                if role_ok.is_none() {
                    Some("droit_retire")
                } else if statut_periode_tx(&mut tx, etab, periode_id).await? != NotePeriodeStatut::Fermee {
                    Some("periode_rouverte")
                } else if !self.v15_controle_frais(&mut tx, etab, classe_id, periode_id, realise_le).await? {
                    Some("controle_perime")
                } else {
                    None
                }
            };
            if let Some(code) = echec {
                self.v15_clore_programmation(etab, id, Some(code), 0, maintenant).await?;
                rapport.echouees += 1;
                continue;
            }
            let role = role_ok.unwrap_or_default();
            // Contre-revue M1 (3) : la programmation est VERROUILLÉE (`FOR UPDATE SKIP LOCKED`) pendant toute la
            // publication, puis close dans la même transaction. Une annulation concurrente attend et trouve la
            // programmation exécutée (409) ; une programmation déjà annulée, ou prise par un autre publieur, est sautée.
            let mut verrou = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let encore: Option<(Uuid,)> = sqlx::query_as(
                "SELECT id FROM eva_v15_programmation
                  WHERE etablissement_id = $1 AND id = $2 AND statut = 'programmee'
                  FOR UPDATE SKIP LOCKED",
            )
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *verrou)
            .await
            .map_err(db)?;
            if encore.is_none() {
                continue;
            }
            let publication = self
                .publier_bulletins_for_actor(etab, auteur, &role, &PublierBulletinsBody { classe_id, periode_id })
                .await;
            // Contre-revue M1 (2, 4) : un bloquant relu à l'heure clôt en `controle_bloquant` ; toute autre erreur de
            // publication clôt en `publication_impossible`, sans arrêter les programmations suivantes.
            let (echec, nb) = match publication {
                Ok(r) => (None, r.bulletins.len() as u32),
                Err(EntDbError::ConflitDossier(m)) if m == BLOQUE_RESTRICTION_NON_RATTACHEE => {
                    (Some("controle_bloquant"), 0)
                }
                Err(EntDbError::ConflitDossier(m)) if m.starts_with("période rouverte") => (Some("periode_rouverte"), 0),
                Err(e) => {
                    tracing::warn!(programmation = %id, erreur = %e, "publication programmée impossible");
                    (Some("publication_impossible"), 0)
                }
            };
            let clos = match echec {
                Some(code) => sqlx::query(
                    "UPDATE eva_v15_programmation SET statut = 'echouee', echec_code = $3
                      WHERE etablissement_id = $1 AND id = $2 AND statut = 'programmee'",
                )
                .bind(etab)
                .bind(id)
                .bind(code),
                None => sqlx::query(
                    "UPDATE eva_v15_programmation SET statut = 'executee', executee_le = $3, nb_publies = $4
                      WHERE etablissement_id = $1 AND id = $2 AND statut = 'programmee'",
                )
                .bind(etab)
                .bind(id)
                .bind(maintenant)
                .bind(nb as i32),
            }
            .execute(&mut *verrou)
            .await
            .map_err(db)?;
            verrou.commit().await.map_err(db)?;
            if clos.rows_affected() != 1 {
                continue;
            }
            if echec.is_some() {
                rapport.echouees += 1;
            } else {
                rapport.executees += 1;
                rapport.bulletins_publies += nb;
            }
        }
        Ok(rapport)
    }

    // ── EVA-244 : guichet ──

    pub async fn eva_v15_guichet_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<GuichetEleveDto, EntDbError> {
        self.v15_exiger_secretariat(etab, acteur, role).await?;
        // M4 : le guichet nomme les responsables et leurs restrictions.
        self.v15_exiger_action(etab, acteur, role, Action::ResponsablesLire).await?;
        // E7 (socle 2) : un élève en confidentialité renforcée est absent pour un tiers.
        if self.eleve_cache_au_tiers(etab, acteur, role, eleve_id).await? {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(eleve_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        existe.ok_or_else(introuvable)?;
        let calc = calculer_destinataires(&mut tx, etab, eleve_id, maintenant).await?;
        let ids: Vec<Uuid> = calc.personnes.iter().map(|p| p.0).collect();
        let noms: HashMap<Uuid, (String, Option<String>)> = sqlx::query_as::<_, (Uuid, String, Option<String>)>(
            "SELECT id, nom, prenom FROM ent_personne WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .map(|(i, n, p)| (i, (n, p)))
        .collect();
        let personnes = calc
            .personnes
            .iter()
            .map(|(pid, ok)| {
                let (nom, prenom) = noms.get(pid).cloned().unwrap_or_default();
                let restreinte = calc.restreintes.contains(pid);
                RestrictionPersonneDto {
                    personne_id: *pid,
                    nom,
                    prenom,
                    peut_recevoir: *ok,
                    bandeau: restreinte.then(|| BANDEAU_RESTRICTION.to_string()),
                }
            })
            .collect();
        Ok(GuichetEleveDto { eleve_id, personnes, restriction_non_rattachee: calc.restriction_non_rattachee })
    }

    // ── EVA-248 / EVA-249 : lots d'impression ──

    /// EVA-250 : les relevés de notes d'une classe en un seul PDF, un élève par page (rencontre parents-professeurs).
    /// Résultats **publiés** seulement, avec la mention « provisoire » tant que les notes ne sont pas arrêtées. Un élève
    /// en confidentialité renforcée est écarté quand l'acteur n'a pas le droit de le voir.
    pub async fn eva_v15_releves_lot_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        body: &ProduireRelevesBody,
    ) -> Result<(String, Vec<u8>), EntDbError> {
        self.v15_exiger_secretariat(etab, acteur, role).await?;
        let classe = self.v15_classe_existe(etab, body.classe_id).await?;
        let periode = self.eva_periode(etab, body.periode_id).await?;
        let effectif = self
            .eva_effectif(
                etab,
                Some(body.classe_id),
                None,
                periode.date_debut,
                periode.date_fin,
            )
            .await?;
        let ids: Vec<Uuid> = effectif.iter().map(|e| e.0).collect();
        let etab_nom = self.eva_nom_etablissement(etab).await?;
        let profil = self.profil_champs(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let caches = self
            .proteges_caches_conn(&mut tx, etab, role, &profil, &ids)
            .await?;
        // Le relevé se lit sur la période de l'année de la classe (périodisation), pas sur la période de notes.
        let periode_annee: Option<Uuid> = sqlx::query_scalar("SELECT ent_periode_de_note_pour_classe($1, $2, $3)")
            .bind(etab)
            .bind(body.periode_id)
            .bind(body.classe_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let periode_annee = periode_annee.ok_or_else(|| refus("cette période n'a pas de calendrier pour la classe"))?;
        tx.commit().await.map_err(db)?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut d = Document::new(Meta {
            titre: format!("Relevés de notes — {classe} — {}", periode.libelle),
            auteur: etab_nom.clone(),
            creation: None,
        })
        .avec_en_tete(&format!("{etab_nom} — Relevé de notes"))
        .avec_pied(&format!(
            "Relevé au {} : ne remplace pas le bulletin",
            jour.format("%d/%m/%Y")
        ));
        let mut pages = 0u32;
        for (eleve, nom, prenom) in effectif.iter().filter(|e| !caches.contains(&e.0)) {
            let r = self
                .eva_v7_releve_contenu(etab, acteur, role, *eleve, periode_annee, jour)
                .await?;
            if pages > 0 {
                d.saut_de_page();
            }
            pages += 1;
            d.titre(&format!("{prenom} {nom}"));
            d.paragraphe(&format!("Classe : {classe} · {}", periode.libelle));
            if let Some(m) = &r.mention_provisoire {
                d.paragraphe(m);
            }
            if r.matieres.iter().all(|m| m.resultats.is_empty()) {
                d.paragraphe("Aucune note publiée sur la période.");
                continue;
            }
            let mut t = Tableau::new(vec![
                Colonne::new("Matière", 2.5, Align::Gauche),
                Colonne::new("Notes publiées", 6.0, Align::Gauche),
                Colonne::new("Moyenne", 1.2, Align::Droite),
            ]);
            for m in &r.matieres {
                let notes: Vec<String> = m
                    .resultats
                    .iter()
                    .map(|x| {
                        let valeur = x
                            .valeur_m
                            .map(milliemes_fr)
                            .unwrap_or_else(|| x.abreviation.clone());
                        format!(
                            "{valeur}/{} ({})",
                            milliemes_fr(x.bareme_m),
                            x.date_eval.format("%d/%m")
                        )
                    })
                    .collect();
                t.lignes.push(Ligne::new(vec![
                    m.matiere_libelle.clone(),
                    notes.join(" ; "),
                    m.moyenne_m.map(milliemes_fr).unwrap_or_default(),
                ]));
            }
            d.tableau(&t);
            if let Some(g) = r.moyenne_generale_m {
                d.paragraphe(&format!(
                    "Moyenne générale : {} / {}",
                    milliemes_fr(g),
                    milliemes_fr(r.echelle_m)
                ));
            }
        }
        if pages == 0 {
            return Err(refus("aucun élève à imprimer dans cette classe"));
        }
        Ok((
            format!("releves-{}.pdf", periode.code.to_lowercase()),
            d.octets(),
        ))
    }

    pub async fn eva_v15_produire_lot_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        body: &ProduireLotBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(LotImpressionDto, Vec<u8>), EntDbError> {
        self.v15_exiger_secretariat(etab, acteur, role).await?;
        // M4 : le bordereau porte le nom et l'adresse de chaque responsable destinataire papier.
        self.v15_exiger_action(etab, acteur, role, Action::ResponsablesAdressesLire).await?;
        let rectificatif = match body.nature.as_str() {
            "initial" => false,
            "rectificatif" => true,
            _ => return Err(refus("nature de lot inconnue")),
        };
        let classe = self.v15_classe_existe(etab, body.classe_id).await?;
        let periode = self.eva_periode(etab, body.periode_id).await?;
        let ids: Vec<Uuid> = self
            .eva_effectif(etab, Some(body.classe_id), None, periode.date_debut, periode.date_fin)
            .await?
            .into_iter()
            .map(|e| e.0)
            .collect();
        let etab_nom = self.eva_nom_etablissement(etab).await?;
        let profil = self.profil_champs(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Contre-revue E2 (c), défaut prudent (D-069) : le lot d'un tiers ne porte ni le nom ni les responsables d'un
        // élève en confidentialité renforcée ; il est compté (`nb_eleves_proteges`), son envoi relève de la direction.
        let caches = self.proteges_caches_conn(&mut tx, etab, role, &profil, &ids).await?;
        let publies = self
            .v15_bulletins_courants(&mut tx, etab, body.periode_id, &ids, &["publie"])
            .await?;
        // (bulletin publié, destinataire papier) : pour le lot initial, les destinataires papier figés de la version
        // publiée ; pour le rectificatif, ceux d'une version antérieure (la seule v2 part, « bulletin rectifié »).
        let mut a_envoyer: Vec<(Uuid, Uuid)> = Vec::new();
        let mut ecartes = 0u32;
        let mut publies_tries: Vec<&BulletinCourant> = publies.values().collect();
        publies_tries.sort_by_key(|b| (b.eleve_id, b.version));
        let mut nb_eleves_proteges = 0u32;
        for b in publies_tries {
            if rectificatif && b.version < 2 {
                continue;
            }
            if caches.contains(&b.eleve_id) {
                nb_eleves_proteges += 1;
                continue;
            }
            let personnes: Vec<(Uuid,)> = if rectificatif {
                sqlx::query_as(
                    "SELECT DISTINCT d.personne_id FROM eva_v15_destinataire d
                       JOIN ent_bulletin o ON o.etablissement_id = d.etablissement_id AND o.id = d.bulletin_id
                      WHERE d.etablissement_id = $1 AND o.eleve_id = $2 AND o.periode_id = $3 AND o.version < $4
                        AND d.canal = 'papier' AND d.personne_id IS NOT NULL",
                )
                .bind(etab)
                .bind(b.eleve_id)
                .bind(body.periode_id)
                .bind(b.version)
            } else {
                sqlx::query_as(
                    "SELECT personne_id FROM eva_v15_destinataire
                      WHERE etablissement_id = $1 AND bulletin_id = $2 AND canal = 'papier' AND personne_id IS NOT NULL",
                )
                .bind(etab)
                .bind(b.id)
            }
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            if personnes.is_empty() {
                continue;
            }
            // R-V39 : les droits sont relus à l'instant de l'impression.
            let maintenant_calc = calculer_destinataires(&mut tx, etab, b.eleve_id, maintenant).await?;
            let encore: HashSet<Uuid> = maintenant_calc
                .retenus
                .iter()
                .filter(|d| d.qualite == "responsable")
                .filter_map(|d| d.personne_id)
                .collect();
            for (p,) in personnes {
                if encore.contains(&p) {
                    a_envoyer.push((b.id, p));
                } else {
                    ecartes += 1;
                }
            }
        }
        // Fiches des destinataires (adresse relue maintenant ; une adresse devenue protégée ou vide écarte l'envoi).
        let pers_ids: Vec<Uuid> = a_envoyer.iter().map(|x| x.1).collect::<HashSet<_>>().into_iter().collect();
        type Fiche = (Uuid, String, Option<String>, Option<String>);
        let fiches: HashMap<Uuid, Fiche> = sqlx::query_as::<_, Fiche>(
            "SELECT id, nom, prenom, adresse FROM ent_personne WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(&pers_ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .map(|f| (f.0, f))
        .collect();
        // Foyer de chaque (élève, personne) : deux responsables ne partagent une enveloppe que s'ils sont du même foyer.
        let foyers: HashMap<Uuid, Option<Uuid>> = sqlx::query_as::<_, (Uuid, Option<Uuid>)>(
            "SELECT DISTINCT ON (personne_id) personne_id, foyer_id FROM ent_eleve_lien
              WHERE etablissement_id = $1 AND personne_id = ANY($2) AND eleve_id = ANY($3)
              ORDER BY personne_id, foyer_id NULLS LAST",
        )
        .bind(etab)
        .bind(&pers_ids)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let bulletins: HashMap<Uuid, &BulletinCourant> = publies.values().map(|b| (b.id, b)).collect();
        let eleves_noms: HashMap<Uuid, (String, String)> = sqlx::query_as::<_, (Uuid, String, String)>(
            "SELECT id, nom, prenom FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .map(|(i, n, p)| (i, (n, p)))
        .collect();
        // Enveloppes : clé = (adresse normalisée, foyer) si la personne a un foyer, sinon (adresse, personne).
        #[derive(Default)]
        struct Env {
            adresse: String,
            personnes: Vec<Uuid>,
            bulletins: Vec<Uuid>,
            pieces: Vec<(Uuid, Uuid)>,
        }
        let mut envs: BTreeMap<(String, Uuid), Env> = BTreeMap::new();
        for (bid, p) in &a_envoyer {
            let Some(f) = fiches.get(p) else { ecartes += 1; continue };
            let Some(adr) = f.3.as_deref().map(str::trim).filter(|a| !a.is_empty()) else {
                ecartes += 1;
                continue;
            };
            let groupe = foyers.get(p).copied().flatten().unwrap_or(*p);
            let e = envs.entry((adresse_normalisee(adr), groupe)).or_default();
            e.adresse = adr.to_string();
            if !e.personnes.contains(p) {
                e.personnes.push(*p);
            }
            if !e.bulletins.contains(bid) {
                e.bulletins.push(*bid);
            }
            e.pieces.push((*p, *bid));
        }
        // Pages de chaque bulletin (lues sur l'objet stocké).
        let mut pages: HashMap<Uuid, u32> = HashMap::new();
        for b in envs.values().flat_map(|e| e.bulletins.iter()) {
            if let std::collections::hash_map::Entry::Vacant(v) = pages.entry(*b) {
                let key = &bulletins[b].storage_key;
                let octets = self.lire_objet(etab, key).await?;
                v.insert(pages_pdf(&octets).max(1));
            }
        }
        let mut enveloppes = Vec::new();
        for (rang, e) in envs.values().enumerate() {
            let destinataires = e
                .personnes
                .iter()
                .map(|p| {
                    let f = &fiches[p];
                    match &f.2 {
                        Some(pr) if !pr.trim().is_empty() => format!("{pr} {}", f.1),
                        _ => f.1.clone(),
                    }
                })
                .collect();
            let bulletins_txt = e
                .bulletins
                .iter()
                .map(|b| {
                    let bc = bulletins[b];
                    let (n, p) = eleves_noms.get(&bc.eleve_id).cloned().unwrap_or_default();
                    format!("{p} {n} (version {})", bc.version)
                })
                .collect();
            let nb_pages = e.bulletins.iter().map(|b| pages[b]).sum::<u32>() * e.personnes.len() as u32;
            enveloppes.push(EnveloppeDto {
                rang: rang as u32 + 1,
                destinataires,
                adresse: e.adresse.clone(),
                bulletins: bulletins_txt,
                pages: nb_pages,
            });
        }
        let nb_bulletins: u32 = envs.values().map(|e| e.pieces.len() as u32).sum();
        let nb_pages: u32 = enveloppes.iter().map(|e| e.pages).sum();
        // Bordereau du lot (le secrétariat imprime chaque bulletin nominatif depuis son PDF).
        let mut d = Document::new(Meta {
            titre: format!("Lot d'impression — {classe} — {}", periode.libelle),
            auteur: etab_nom.clone(),
            creation: None,
        })
        .avec_en_tete(&format!("{etab_nom} — Lot d'impression des bulletins"))
        .avec_pied("Document interne du secrétariat : ne pas joindre aux envois");
        d.titre(if rectificatif { "Envoi du bulletin rectifié" } else { "Envoi des bulletins" });
        d.paragraphe(&format!("Classe : {classe} · {}", periode.libelle));
        if rectificatif {
            d.paragraphe("Mention à porter : « Bulletin rectifié ». Seule la version rectifiée est envoyée.");
        }
        d.paragraphe(&format!(
            "{} envoi(s), {} bulletin(s), {} page(s) ; {} destinataire(s) papier écarté(s) à l'impression.",
            enveloppes.len(),
            nb_bulletins,
            nb_pages,
            ecartes
        ));
        let mut t = Tableau::new(vec![
            Colonne::new("N°", 0.8, Align::Droite),
            Colonne::new("Destinataire(s)", 3.0, Align::Gauche),
            Colonne::new("Adresse", 4.0, Align::Gauche),
            Colonne::new("Bulletins", 4.0, Align::Gauche),
            Colonne::new("Pages", 1.0, Align::Droite),
        ]);
        for e in &enveloppes {
            t.lignes.push(Ligne::new(vec![
                e.rang.to_string(),
                e.destinataires.join(" et "),
                e.adresse.clone(),
                e.bulletins.join(" ; "),
                e.pages.to_string(),
            ]));
        }
        d.tableau(&t);
        let pdf = d.octets();
        let lot_id = Uuid::new_v4();
        let key = ObjectStore::key_for(etab, "bulletins-lots", lot_id, "pdf");
        let info = self.objet_put(&key, &pdf).await?;
        crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some("application/pdf")).await?;
        sqlx::query(
            "INSERT INTO eva_v15_lot (id, etablissement_id, classe_id, periode_id, nature, nb_envois, nb_bulletins,
                                      nb_pages, nb_ecartes, storage_key, empreinte, octets, produit_par, produit_le)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
        )
        .bind(lot_id)
        .bind(etab)
        .bind(body.classe_id)
        .bind(body.periode_id)
        .bind(&body.nature)
        .bind(enveloppes.len() as i32)
        .bind(nb_bulletins as i32)
        .bind(nb_pages as i32)
        .bind(ecartes as i32)
        .bind(&key)
        .bind(empreinte(&pdf))
        .bind(pdf.len() as i32)
        .bind(acteur)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (rang, e) in envs.values().enumerate() {
            for (p, b) in &e.pieces {
                sqlx::query(
                    "INSERT INTO eva_v15_lot_piece (id, etablissement_id, lot_id, enveloppe, personne_id, bulletin_id)
                     VALUES ($1, $2, $3, $4, $5, $6)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(lot_id)
                .bind(rang as i32 + 1)
                .bind(p)
                .bind(b)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok((
            LotImpressionDto {
                id: lot_id,
                nature: body.nature.clone(),
                nb_envois: enveloppes.len() as u32,
                nb_bulletins,
                nb_pages,
                nb_ecartes: ecartes,
                nb_eleves_proteges,
                enveloppes,
            },
            pdf,
        ))
    }

    /// EVA-248 : un seul fichier à imprimer pour un lot, enveloppe par enveloppe, un exemplaire par destinataire. Les
    /// droits sont relus : s'ils ont changé depuis le lot, on refuse (le lot est à refaire).
    pub async fn eva_v15_impression_lot_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lot_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(String, Vec<u8>), EntDbError> {
        self.v15_exiger_secretariat(etab, acteur, role).await?;
        self.v15_exiger_action(etab, acteur, role, Action::ResponsablesAdressesLire).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lot: Option<(String,)> =
            sqlx::query_as("SELECT nature FROM eva_v15_lot WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(lot_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let (nature,) = lot.ok_or_else(introuvable)?;
        let pieces: Vec<(Uuid, Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT p.personne_id, p.bulletin_id, b.eleve_id, b.statut
               FROM eva_v15_lot_piece p
               JOIN ent_bulletin b ON b.etablissement_id = p.etablissement_id AND b.id = p.bulletin_id
              WHERE p.etablissement_id = $1 AND p.lot_id = $2
              ORDER BY p.enveloppe, b.eleve_id, p.personne_id",
        )
        .bind(etab)
        .bind(lot_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let perime = || conflit("les droits ou les bulletins ont changé depuis ce lot : refaites le lot");
        for (personne, _, eleve, statut) in &pieces {
            let calc = calculer_destinataires(&mut tx, etab, *eleve, maintenant).await?;
            let retenu = calc.retenus.iter().any(|d| d.qualite == "responsable" && d.personne_id == Some(*personne));
            if statut != "publie" || !retenu || self.eleve_cache_au_tiers_conn(&mut tx, etab, acteur, role, *eleve).await? {
                return Err(perime());
            }
        }
        tx.commit().await.map_err(db)?;
        let habillage = self.habillage_documents(etab).await?;
        let mention = (nature == "rectificatif").then_some("Bulletin rectifié");
        let mut modeles = Vec::with_capacity(pieces.len());
        for (_, bulletin, ..) in &pieces {
            let (_, contenu, ..) = self.eva_bulletin_accessible(etab, acteur, role, *bulletin).await?;
            let c: BulletinContenuDto = serde_json::from_value(contenu).map_err(|_| refus("bulletin illisible"))?;
            modeles.push(crate::bulletin_reglages::modele_habille(&c, mention, Some(&habillage)));
        }
        let pdf = domain_eleve::bulletin_trame::rendre_groupe(&modeles, domain_eleve::bulletin_trame::Exemplaire::Famille)
            .map_err(|_| refus("un bulletin du lot ne s'imprime pas en groupe : imprimez-les un par un"))?;
        Ok((format!("bulletins-a-imprimer-{}.pdf", lot_id.simple()), pdf))
    }

    // ── EVA-251 : duplicata ──

    /// Duplicata de la version publiée d'un bulletin, pour un demandeur dont les droits sont relus à l'instant (R-V39).
    /// Un demandeur sous restriction, sans lien ou sans le droit reçoit un refus neutre (aucun motif).
    pub async fn eva_v15_duplicata_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        body: &DuplicataBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(String, Vec<u8>), EntDbError> {
        self.v15_exiger_secretariat(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let b: Option<(Uuid, String, serde_json::Value, i32)> = sqlx::query_as(
            "SELECT eleve_id, statut, contenu, version FROM ent_bulletin WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(body.bulletin_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (eleve, statut, mut contenu, version) = b.ok_or_else(introuvable)?;
        if self.eleve_cache_au_tiers_conn(&mut tx, etab, acteur, role, eleve).await? {
            return Err(introuvable());
        }
        if statut != "publie" {
            return Err(conflit("seule la version publiée d'un bulletin se délivre en duplicata"));
        }
        let personne = match (body.demandeur_qualite.as_str(), body.demandeur_personne_id) {
            ("responsable", Some(p)) => {
                let calc = calculer_destinataires(&mut tx, etab, eleve, maintenant).await?;
                if !calc.personnes.iter().any(|(id, ok)| *id == p && *ok) || calc.restriction_non_rattachee {
                    return Err(refus("demande non recevable au guichet : voir la direction"));
                }
                Some(p)
            }
            ("eleve", None) => {
                // Contre-revue V15 (écrans) : l'élève lui-même est relu comme un responsable. Sujet gelé ou restriction
                // qui ne vise aucune personne identifiée : en cas de doute, refus neutre, voir la direction.
                let calc = calculer_destinataires(&mut tx, etab, eleve, maintenant).await?;
                let gele = sujet_gele(&mut tx, etab, "eleve", eleve).await.map_err(db)?;
                if gele || calc.restriction_non_rattachee {
                    return Err(refus("demande non recevable au guichet : voir la direction"));
                }
                None
            }
            _ => return Err(refus("qualité du demandeur invalide")),
        };
        // L'agent qui délivre le duplicata lit le fichier : sans la rubrique s'il n'a pas à la connaître (la famille la garde
        // sur son exemplaire en ligne).
        crate::evaluations_bulletin::taire_accompagnements(role, &mut contenu);
        let c: BulletinContenuDto = serde_json::from_value(contenu).map_err(|_| refus("bulletin illisible"))?;
        let (jour,): (NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1, $2)")
            .bind(etab)
            .bind(maintenant)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let mention = format!("Duplicata délivré le {}", jour.format("%d/%m/%Y"));
        let habillage = self.habillage_documents(etab).await?;
        let pdf = rendre_bulletin_pdf_mention(&c, Some(&mention), Some(&habillage));
        sqlx::query(
            "INSERT INTO eva_v15_duplicata (id, etablissement_id, bulletin_id, eleve_id, demandeur_qualite,
                                            demandeur_personne_id, empreinte, delivre_par, delivre_le)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(body.bulletin_id)
        .bind(eleve)
        .bind(&body.demandeur_qualite)
        .bind(personne)
        .bind(empreinte(&pdf))
        .bind(acteur)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok((format!("duplicata-bulletin-{}-v{version}.pdf", c.periode_code.to_lowercase()), pdf))
    }

    // ── EVA-252 : archives ──

    pub async fn eva_v15_rechercher_archives_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        body: &RechercheArchivesBody,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<EleveArchiveDto>, EntDbError> {
        self.v15_exiger_secretariat(etab, acteur, role).await?;
        let net = |s: &Option<String>| s.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
        let (nom, prenom, ine) = (net(&body.nom), net(&body.prenom), net(&body.ine));
        let mut criteres: Vec<&str> = Vec::new();
        if nom.is_some() {
            criteres.push("nom");
        }
        if prenom.is_some() {
            criteres.push("prenom");
        }
        if body.naissance.is_some() {
            criteres.push("naissance");
        }
        if ine.is_some() {
            criteres.push("ine");
        }
        if body.annee_id.is_some() {
            criteres.push("annee");
        }
        if criteres.is_empty() {
            return Err(refus("au moins un critère de recherche"));
        }
        if nom.as_deref().is_some_and(|n| n.chars().count() < 2) {
            return Err(refus("nom : au moins deux lettres"));
        }
        for v in [&nom, &prenom, &ine].into_iter().flatten() {
            texte_borne(v, 120)?;
        }
        let like = |s: &Option<String>| {
            s.as_ref().map(|v| format!("{}%", v.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")))
        };
        let profil = self.profil_champs(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type E = (Uuid, String, String, Option<NaiveDate>, Option<NaiveDate>);
        let mut eleves: Vec<E> = sqlx::query_as(
            "SELECT e.id, e.nom, e.prenom, e.date_naissance, e.date_sortie FROM ent_eleve e
              WHERE e.etablissement_id = $1
                AND ($2::text IS NULL OR e.nom ILIKE $2 OR e.nom_naissance ILIKE $2)
                AND ($3::text IS NULL OR e.prenom ILIKE $3 OR EXISTS (SELECT 1 FROM unnest(e.prenoms) x WHERE x ILIKE $3))
                AND ($4::date IS NULL OR e.date_naissance = $4)
                AND ($5::text IS NULL OR upper(e.ine) = upper($5))
                AND EXISTS (SELECT 1 FROM ent_bulletin b
                             JOIN ent_note_periode np ON np.etablissement_id = b.etablissement_id AND np.id = b.periode_id
                             LEFT JOIN ent_annee_scolaire a ON a.etablissement_id = b.etablissement_id AND a.id = $6
                            WHERE b.etablissement_id = e.etablissement_id AND b.eleve_id = e.id AND b.statut = 'publie'
                              AND ($6::uuid IS NULL OR (np.date_debut >= a.date_debut AND np.date_fin <= a.date_fin)))
              ORDER BY e.nom, e.prenom, e.id LIMIT 50",
        )
        .bind(etab)
        .bind(like(&nom))
        .bind(like(&prenom))
        .bind(body.naissance)
        .bind(&ine)
        .bind(body.annee_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // E7 (socle 2) : un élève en confidentialité renforcée n'apparaît pas à un tiers ; le journal compte ce qui
        // est rendu.
        let tous: Vec<Uuid> = eleves.iter().map(|e| e.0).collect();
        let caches = self.proteges_caches_conn(&mut tx, etab, role, &profil, &tous).await?;
        eleves.retain(|e| !caches.contains(&e.0));
        let ids: Vec<Uuid> = eleves.iter().map(|e| e.0).collect();
        type B = (Uuid, Uuid, String, i32, Option<DateTime<Utc>>);
        let bulletins: Vec<B> = sqlx::query_as(
            "SELECT b.id, b.eleve_id, np.libelle, b.version, b.publie_le FROM ent_bulletin b
               JOIN ent_note_periode np ON np.etablissement_id = b.etablissement_id AND np.id = b.periode_id
              WHERE b.etablissement_id = $1 AND b.eleve_id = ANY($2) AND b.statut = 'publie'
              ORDER BY np.date_debut, b.version",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO eva_v15_archive_recherche (id, etablissement_id, par_user_id, criteres, nb_resultats, recherche_le)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(acteur)
        .bind(criteres.iter().map(|s| s.to_string()).collect::<Vec<_>>())
        .bind(eleves.len() as i32)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(eleves
            .into_iter()
            .map(|(id, nom, prenom, date_naissance, date_sortie)| EleveArchiveDto {
                eleve_id: id,
                nom,
                prenom,
                date_naissance,
                date_sortie,
                bulletins: bulletins
                    .iter()
                    .filter(|b| b.1 == id)
                    .map(|b| BulletinArchiveDto { bulletin_id: b.0, periode_libelle: b.2.clone(), version: b.3, publie_le: b.4 })
                    .collect(),
            })
            .collect())
    }

    // ── EVA-254 : registre annuel ──

    pub async fn eva_v15_constituer_registre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        body: &RegistreBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RegistreDto, EntDbError> {
        self.v15_exiger_secretariat(etab, acteur, role).await?;
        let dua = body.dua_ans.unwrap_or(50);
        if dua != 50 && dua != 10 {
            return Err(refus("durée d'utilité administrative : 10 ou 50 ans"));
        }
        let classe = self.v15_classe_existe(etab, body.classe_id).await?;
        let etab_nom = self.eva_nom_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee: Option<(String, NaiveDate, NaiveDate)> = sqlx::query_as(
            "SELECT libelle, date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(body.annee_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (annee_lib, debut, fin) = annee.ok_or_else(introuvable)?;
        drop(tx);
        let ids: Vec<Uuid> = self
            .eva_effectif(etab, Some(body.classe_id), None, debut, fin)
            .await?
            .into_iter()
            .map(|e| e.0)
            .collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type R = (Uuid, String, String, String, i32, String);
        let pieces: Vec<R> = sqlx::query_as(
            "SELECT b.id, e.nom, e.prenom, np.libelle, b.version, b.empreinte FROM ent_bulletin b
               JOIN ent_eleve e ON e.etablissement_id = b.etablissement_id AND e.id = b.eleve_id
               JOIN ent_note_periode np ON np.etablissement_id = b.etablissement_id AND np.id = b.periode_id
              WHERE b.etablissement_id = $1 AND b.eleve_id = ANY($2) AND b.statut = 'publie'
                AND np.date_debut >= $3 AND np.date_fin <= $4
              ORDER BY e.nom, e.prenom, np.date_debut, b.id",
        )
        .bind(etab)
        .bind(&ids)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if pieces.is_empty() {
            return Err(conflit("aucun bulletin publié pour cette classe et cette année"));
        }
        let (version,): (i32,) = sqlx::query_as(
            "SELECT COALESCE(max(version), 0) + 1 FROM eva_v15_registre
              WHERE etablissement_id = $1 AND annee_id = $2 AND classe_id = $3",
        )
        .bind(etab)
        .bind(body.annee_id)
        .bind(body.classe_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let conserver = fin.with_year(fin.year() + dua).unwrap_or(fin + Duration::days(365 * dua as i64));
        let mut d = Document::new(Meta {
            titre: format!("Registre des bulletins — {classe} — {annee_lib}"),
            auteur: etab_nom.clone(),
            creation: None,
        })
        .avec_en_tete(&format!("{etab_nom} — Registre annuel des bulletins (exemplaire de l'établissement)"))
        .avec_pied(&format!("Registre version {version} — conservation jusqu'au {}", conserver.format("%d/%m/%Y")));
        d.titre("Registre annuel des bulletins");
        d.paragraphe(&format!("Classe : {classe} · Année : {annee_lib} · Version {version}"));
        d.paragraphe(&format!(
            "Durée d'utilité administrative : {dua} ans (jusqu'au {}). Chaque bulletin est référencé par son empreinte ; \
             le fichier publié est conservé sans modification.",
            conserver.format("%d/%m/%Y")
        ));
        let mut t = Tableau::new(vec![
            Colonne::new("Élève", 4.0, Align::Gauche),
            Colonne::new("Période", 3.0, Align::Gauche),
            Colonne::new("Version", 1.2, Align::Droite),
            Colonne::new("Empreinte", 4.0, Align::Gauche),
        ]);
        for p in &pieces {
            t.lignes.push(Ligne::new(vec![
                format!("{} {}", p.1, p.2),
                p.3.clone(),
                p.4.to_string(),
                p.5.chars().take(16).collect::<String>(),
            ]));
        }
        d.tableau(&t);
        // EVA-254, seconde moitié : les procès-verbaux VALIDÉS des conseils de la classe dans l'année.
        let pv: Vec<(NaiveDate, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT c.debut::date, p.texte_synthese, p.interventions_delegues
               FROM cns_conseil c JOIN cns_pv p ON p.etablissement_id = c.etablissement_id AND p.conseil_id = c.id
              WHERE c.etablissement_id = $1 AND c.classe_id = $2 AND p.etat = 'valide'
                AND c.debut::date >= $3 AND c.debut::date <= $4
              ORDER BY c.debut",
        )
        .bind(etab)
        .bind(body.classe_id)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (le, synthese, interventions) in &pv {
            d.paragraphe(&format!("Procès-verbal du conseil de classe du {}", le.format("%d/%m/%Y")));
            if let Some(x) = synthese {
                d.paragraphe(x);
            }
            if let Some(x) = interventions {
                d.paragraphe(&format!("Interventions des délégués : {x}"));
            }
        }
        let pdf = d.octets();
        let id = Uuid::new_v4();
        let key = ObjectStore::key_for(etab, "bulletins-registres", id, "pdf");
        let info = self.objet_put(&key, &pdf).await?;
        crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some("application/pdf")).await?;
        let emp = empreinte(&pdf);
        sqlx::query(
            "INSERT INTO eva_v15_registre (id, etablissement_id, annee_id, classe_id, version, nb_bulletins, dua_ans,
                                           conserver_jusqu_au, storage_key, empreinte, octets, constitue_par, constitue_le)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        )
        .bind(id)
        .bind(etab)
        .bind(body.annee_id)
        .bind(body.classe_id)
        .bind(version)
        .bind(pieces.len() as i32)
        .bind(dua)
        .bind(conserver)
        .bind(&key)
        .bind(&emp)
        .bind(pdf.len() as i32)
        .bind(acteur)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for p in &pieces {
            sqlx::query(
                "INSERT INTO eva_v15_registre_piece (id, etablissement_id, registre_id, bulletin_id, empreinte)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(p.0)
            .bind(&p.5)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(RegistreDto {
            id,
            version,
            nb_bulletins: pieces.len() as u32,
            dua_ans: dua,
            conserver_jusqu_au: conserver,
            empreinte: emp,
        })
    }

    // ── EVA-255 : dossier de transfert ──

    /// Dossier de transfert d'un élève parti : bulletins publiés, état civil (R-V36), aucune rubrique
    /// « accompagnements » (R-V37). Refusé tant qu'une note de l'élève, datée d'avant son départ, n'est pas publiée
    /// (R-V42 : le dossier part de l'état publié et figé).
    pub async fn eva_v15_dossier_transfert_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(TransfertDto, String, Vec<u8>), EntDbError> {
        self.v15_exiger_secretariat(etab, acteur, role).await?;
        if self.eleve_cache_au_tiers(etab, acteur, role, eleve_id).await? {
            return Err(introuvable());
        }
        let etab_nom = self.eva_nom_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type Id = (Option<NaiveDate>, String, String, Option<String>, Option<Vec<String>>, Option<NaiveDate>, Option<String>);
        let e: Option<Id> = sqlx::query_as(
            "SELECT e.date_sortie, e.nom, e.prenom, e.nom_naissance, e.prenoms, e.date_naissance, e.ine
               FROM ent_eleve e WHERE e.etablissement_id = $1 AND e.id = $2",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (sortie, nom, prenom, nom_naissance, prenoms, naissance, ine) = e.ok_or_else(introuvable)?;
        let Some(depart) = sortie else {
            return Err(conflit("départ non enregistré : poser la date de sortie avant le dossier de transfert"));
        };
        let (non_publiees,): (i64,) = sqlx::query_as(
            "SELECT count(DISTINCT ev.id) FROM eva_resultat r
               JOIN eva_evaluation ev ON ev.etablissement_id = r.etablissement_id AND ev.id = r.evaluation_id
              WHERE r.etablissement_id = $1 AND r.eleve_id = $2 AND r.statut = 'note'
                AND ev.etat = 'ouverte' AND ev.publiee_le IS NULL AND ev.date_eval <= $3",
        )
        .bind(etab)
        .bind(eleve_id)
        .bind(depart)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if non_publiees > 0 {
            return Err(conflit("des évaluations de l'élève ne sont pas publiées : les publier avant le dossier de transfert"));
        }
        // R-V36 : document à un tiers, état civil (nom de naissance, prénoms d'état civil).
        let nom_civil = nom_naissance.filter(|n| !n.trim().is_empty()).unwrap_or(nom);
        let prenoms_civils = prenoms
            .filter(|p| !p.is_empty())
            .map(|p| p.join(", "))
            .unwrap_or(prenom);
        let bulletins: Vec<(Uuid, serde_json::Value)> = sqlx::query_as(
            // CE-88, minimisation : les seuls bulletins de l'année scolaire du départ.
            "SELECT b.id, b.contenu FROM ent_bulletin b
               JOIN ent_note_periode np ON np.etablissement_id = b.etablissement_id AND np.id = b.periode_id
               JOIN ent_annee_scolaire a ON a.etablissement_id = b.etablissement_id
                                        AND $3 BETWEEN a.date_debut AND a.date_fin
              WHERE b.etablissement_id = $1 AND b.eleve_id = $2 AND b.statut = 'publie'
                AND np.date_debut >= a.date_debut AND np.date_fin <= a.date_fin
              ORDER BY np.date_debut, b.id",
        )
        .bind(etab)
        .bind(eleve_id)
        .bind(depart)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut d = Document::new(Meta {
            titre: format!("Dossier de transfert — {nom_civil} {prenoms_civils}"),
            auteur: etab_nom.clone(),
            creation: None,
        })
        .avec_en_tete(&format!("{etab_nom} — Dossier de transfert"))
        .avec_pied("Résultats publiés et figés au jour du départ");
        d.titre("Dossier de transfert");
        d.paragraphe(&format!("Nom : {nom_civil} · Prénoms : {prenoms_civils}"));
        if let Some(n) = naissance {
            d.paragraphe(&format!("Né(e) le {}", n.format("%d/%m/%Y")));
        }
        if let Some(i) = ine.filter(|i| !i.trim().is_empty()) {
            d.paragraphe(&format!("INE : {i}"));
        }
        d.paragraphe(&format!("Date de départ : {}", depart.format("%d/%m/%Y")));
        for (_, contenu) in &bulletins {
            let c: BulletinContenuDto =
                serde_json::from_value(contenu.clone()).map_err(|_| refus("bulletin illisible"))?;
            d.sous_titre(&format!("{} ({} au {})", c.periode_libelle, c.date_debut.format("%d/%m/%Y"), c.date_fin.format("%d/%m/%Y")));
            let mut t = Tableau::new(vec![
                Colonne::new("Matière", 3.5, Align::Gauche),
                Colonne::new("Moyenne", 1.5, Align::Droite),
                Colonne::new("Appréciation", 6.0, Align::Gauche),
            ]);
            for l in &c.lignes {
                t.lignes.push(Ligne::new(vec![
                    l.matiere.clone(),
                    l.moyenne.map(domain_eleve::evaluation::format_fr).unwrap_or_else(|| "—".into()),
                    l.appreciation.clone().unwrap_or_default(),
                ]));
            }
            t.lignes.push(Ligne::grasse(vec![
                "Moyenne générale".to_string(),
                c.moyenne_generale.map(domain_eleve::evaluation::format_fr).unwrap_or_else(|| "—".into()),
                String::new(),
            ]));
            d.tableau(&t);
        }
        let pdf = d.octets();
        let id = Uuid::new_v4();
        let key = ObjectStore::key_for(etab, "bulletins-transferts", id, "pdf");
        let info = self.objet_put(&key, &pdf).await?;
        crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some("application/pdf")).await?;
        let emp = empreinte(&pdf);
        sqlx::query(
            "INSERT INTO eva_v15_transfert (id, etablissement_id, eleve_id, date_depart, nb_bulletins, storage_key,
                                            empreinte, octets, produit_par, produit_le)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve_id)
        .bind(depart)
        .bind(bulletins.len() as i32)
        .bind(&key)
        .bind(&emp)
        .bind(pdf.len() as i32)
        .bind(acteur)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let fichier = format!("dossier-transfert-{}.pdf", id.simple());
        Ok((
            TransfertDto { id, date_depart: depart, nb_bulletins: bulletins.len() as u32, empreinte: emp },
            fichier,
            pdf,
        ))
    }

    /// Lecture d'un lot, d'un registre ou d'un dossier de transfert déjà produit (fichier stocké).
    pub async fn eva_v15_fichier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        nature: &str,
        id: Uuid,
    ) -> Result<(String, Vec<u8>), EntDbError> {
        self.v15_exiger_secretariat(etab, acteur, role).await?;
        let table = match nature {
            "lot" => "eva_v15_lot",
            "registre" => "eva_v15_registre",
            "transfert" => "eva_v15_transfert",
            _ => return Err(introuvable()),
        };
        // Le fichier relu exige les mêmes droits que sa production : le lot porte les adresses des responsables.
        if nature == "lot" {
            self.v15_exiger_action(etab, acteur, role, Action::ResponsablesAdressesLire).await?;
        }
        let eleve = if nature == "transfert" { "eleve_id" } else { "NULL::uuid" };
        let row: Option<(String, Option<Uuid>)> = sqlx::query_as(&format!(
            "SELECT storage_key, {eleve} FROM {table} WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await
        .map_err(db)?;
        let (key, eleve_id) = row.ok_or_else(introuvable)?;
        if let Some(e) = eleve_id {
            if self.eleve_cache_au_tiers(etab, acteur, role, e).await? {
                return Err(introuvable());
            }
        }
        let octets = self.lire_objet(etab, &key).await?;
        Ok((format!("{nature}-{}.pdf", id.simple()), octets))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mot_entier_insensible_a_la_casse() {
        assert!(contient_mot("Bon travail, comme Susan.", "susan"));
        assert!(contient_mot("Élodie progresse", "élodie"));
        assert!(!contient_mot("Susannah participe", "Susan"));
        assert!(!contient_mot("Il a un an d'avance", "an"), "un prénom de moins de trois lettres n'est pas cherché");
        assert!(contient_mot("Aide de Jean-Pierre", "Jean-Pierre"));
        assert!(!contient_mot("Hannahs", "Hannah"));
    }

    #[test]
    fn ancien_eleve_un_an_apres_le_depart() {
        let s = NaiveDate::from_ymd_opt(2031, 7, 4).unwrap();
        assert!(ancien_eleve_dans_le_delai(s, NaiveDate::from_ymd_opt(2032, 7, 4).unwrap()));
        assert!(!ancien_eleve_dans_le_delai(s, NaiveDate::from_ymd_opt(2032, 7, 5).unwrap()));
        let bissextile = NaiveDate::from_ymd_opt(2032, 2, 29).unwrap();
        assert!(ancien_eleve_dans_le_delai(bissextile, NaiveDate::from_ymd_opt(2033, 2, 28).unwrap()));
        assert!(!ancien_eleve_dans_le_delai(bissextile, NaiveDate::from_ymd_opt(2033, 3, 1).unwrap()));
    }

    #[test]
    fn pages_et_adresses() {
        assert_eq!(pages_pdf(b"<< /Type /Pages >> << /Type /Page >> << /Type /Page /X >>"), 2);
        assert_eq!(adresse_normalisee("  3 rue  des Lilas\n75000 PARIS "), "3 rue des lilas 75000 paris");
    }

    #[test]
    fn codes_du_controle_tous_libelles() {
        for c in BLOQUANTS.iter().chain(AVERTISSEMENTS.iter()) {
            assert!(!libelle_code(c).is_empty(), "{c}");
        }
    }
}
