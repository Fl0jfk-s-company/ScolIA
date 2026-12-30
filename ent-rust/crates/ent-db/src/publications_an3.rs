//! Publications, lot AN3 : suivi de lecture, prise de connaissance, relance des non-lecteurs (§11 de la conception
//! du socle 17).
//!
//! * **Ce qui est enregistré** (R-PB19, R-PB20) : la lecture est un **jour** (jamais une heure) ; la prise de
//!   connaissance est le seul geste horodaté, demandé par l'auteur, et porte l'empreinte de la version prise (elle
//!   ne vaut que pour cette version : une correction de fond la rend caduque). Aucun pixel, aucune durée, aucun
//!   appareil, aucun nombre d'ouvertures.
//! * **Suivi des familles** (R-PB18) : par élève, « touché » (au moins un destinataire a lu) et « pleinement » (tous
//!   ont lu) ; les noms rendus sont ceux des **élèves**, jamais l'état de lecture d'un parent à l'autre (R-PB61).
//!   Un responsable dont le lien n'est plus communicant ne compte pas parmi les destinataires joignables.
//! * **Suivi des personnels** : agrégats seulement ; nominatif **uniquement** pour une note à prise de connaissance
//!   (R-PB21).
//! * **Relance** (R-PB22, S17-06) : aux seuls non-lecteurs (ou non-preneurs), deux au plus, une par jour, jamais à
//!   un lien non sollicitable, avis neutre ; aperçu puis confirmation par empreinte (les cibles ont pu changer).
//! * **Familles non touchées de façon répétée** (ANN-231) : au moins trois « informations dues » non lues dans les
//!   trente derniers jours, dans le périmètre de l'acteur ; signal interne, jamais transmis à un tiers.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::publications::{
    charger, introuvable, journal_pub, ConfirmationPublication, PublicationVue, LU_A_JOUR,
    PRISE_A_JOUR,
};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

pub mod types_pub_an3 {
    pub const PUBLICATION_RELANCEE: &str = "publication.relancee";
}

/// Relances au plus par publication (S17-06).
pub const RELANCES_MAX: i16 = 2;
/// Informations dues non lues, sur la fenêtre, à partir desquelles une famille est signalée.
pub const SEUIL_FAMILLE_NON_TOUCHEE: i64 = 3;
/// Fenêtre (jours) du signalement des familles non touchées.
pub const FENETRE_FAMILLE_JOURS: i32 = 30;
const ECHEANCE_MAX_JOURS: i64 = 366;

/// Compte joignable : un personnel dont l'accès est ouvert (parti ou suspendu, il ne lira plus rien) ; pour un élève, le compte de l'élève lui-même, ou un responsable au lien communicant (PD-03).
pub(crate) const JOIGNABLE: &str = "((d.eleve_id IS NULL AND ent_acces_ouvert(d.user_id, d.etablissement_id))
        OR EXISTS (SELECT 1 FROM ent_eleve_compte ec WHERE ec.etablissement_id = d.etablissement_id
                      AND ec.user_id = d.user_id AND ec.eleve_id = d.eleve_id)
        OR EXISTS (SELECT 1 FROM ent_eleve_lien_annonces c WHERE c.etablissement_id = d.etablissement_id
                      AND c.eleve_id = d.eleve_id AND c.user_id = d.user_id))";

/// Compte sollicitable pour une relance : joignable **et**, pour un responsable, lien encore sollicitable
/// (jamais d'une personne « à ne pas solliciter »).
pub(crate) const SOLLICITABLE: &str = "((d.eleve_id IS NULL AND ent_acces_ouvert(d.user_id, d.etablissement_id))
        OR EXISTS (SELECT 1 FROM ent_eleve_compte ec WHERE ec.etablissement_id = d.etablissement_id
                      AND ec.user_id = d.user_id AND ec.eleve_id = d.eleve_id)
        OR EXISTS (SELECT 1 FROM ent_eleve_lien_annonces_sollicitable s WHERE s.etablissement_id = d.etablissement_id
                      AND s.eleve_id = d.eleve_id AND s.user_id = d.user_id AND s.autorite_parentale))";

#[derive(Debug, Clone, Deserialize)]
pub struct ReglagesSuivi {
    #[serde(default)]
    pub prise_connaissance_requise: bool,
    #[serde(default)]
    pub prise_connaissance_echeance: Option<NaiveDate>,
    #[serde(default)]
    pub information_due: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SuiviClasse {
    pub classe: String,
    pub nb_eleves: i64,
    pub touches: i64,
    pub pleinement: i64,
    pub non_touches: i64,
}

/// Un élève dont la famille n'est pas touchée : le nom de l'élève, jamais celui d'un parent (R-PB61).
#[derive(Debug, Clone, Serialize)]
pub struct EleveNonTouche {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    /// Aucun responsable joignable (lien non communicant, pas de compte) : la relance ne l'atteindra pas.
    pub joignable: bool,
}

/// Personnel sans prise de connaissance (note de service à prise de connaissance seulement, R-PB21).
#[derive(Debug, Clone, Serialize)]
pub struct PersonneSansPrise {
    pub user_id: Uuid,
    pub nom: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SuiviPublication {
    pub publication_id: Uuid,
    pub titre: String,
    pub statut: String,
    pub version: i32,
    pub public_vise: String,
    /// `familles` (suivi par élève) ou `personnels` (agrégats).
    pub mode: String,
    pub prise_requise: bool,
    pub prise_echeance: Option<NaiveDate>,
    pub nb_comptes: i64,
    pub nb_comptes_lus: i64,
    pub nb_comptes_prise: i64,
    pub nb_eleves: i64,
    pub touches: i64,
    pub pleinement: i64,
    pub non_touches: i64,
    pub nb_relances: i16,
    pub relances_max: i16,
    pub relance_possible: bool,
    /// Pourquoi la relance n'est pas possible maintenant (vide si elle l'est).
    pub relance_refus: Option<String>,
    /// Deux relances faites et des familles encore non touchées : papier, courrier ou appel (§11.3).
    pub canal_alternatif_propose: bool,
    pub classes: Vec<SuiviClasse>,
    pub non_touches_liste: Vec<EleveNonTouche>,
    pub sans_prise: Vec<PersonneSansPrise>,
    /// L'acteur peut télécharger la preuve de diffusion (note à prise de connaissance, auteur ou direction).
    pub preuve_disponible: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ApercuRelance {
    pub publication_id: Uuid,
    pub numero: i16,
    pub relances_max: i16,
    pub nb_destinataires: usize,
    pub nb_eleves: usize,
    pub empreinte: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RelanceFaite {
    pub publication_id: Uuid,
    pub numero: i16,
    pub relances_restantes: i16,
    pub nb_destinataires: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct PriseConnaissance {
    pub publication_id: Uuid,
    pub version: i32,
    pub pris_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FamilleNonTouchee {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    /// Informations dues, non lues par aucun responsable joignable, sur la fenêtre.
    pub nb_informations_non_lues: i64,
}

#[derive(sqlx::FromRow)]
struct LigneSuivi {
    eleve_id: Option<Uuid>,
    user_id: Uuid,
    lu: bool,
    prise: bool,
    joignable: bool,
}

fn sql_lignes(extra: &str) -> String {
    format!(
        "SELECT d.eleve_id, d.user_id, {LU_A_JOUR} AS lu,
                {PRISE_A_JOUR} AS prise,
                {JOIGNABLE} AS joignable
           FROM ent_pub_destinataire d
           JOIN ent_pub_publication p ON p.etablissement_id = d.etablissement_id AND p.id = d.publication_id
           JOIN ent_pub_version v ON v.etablissement_id = p.etablissement_id AND v.publication_id = p.id
                                 AND v.numero = p.version_courante
           LEFT JOIN ent_pub_lecture l ON l.etablissement_id = p.etablissement_id AND l.publication_id = p.id
                                      AND l.user_id = d.user_id
          WHERE d.etablissement_id = $1 AND d.publication_id = $2 AND d.retire_le IS NULL {extra}"
    )
}

#[derive(sqlx::FromRow)]
struct LignePreuve {
    nom: Option<String>,
    profil: Option<String>,
    present: bool,
    lu_le: Option<NaiveDate>,
    /// Heure de l'établissement.
    pris_le: Option<NaiveDateTime>,
}

/// La liste nominative des personnels n'est ouverte qu'à l'auteur et à la direction (R-PB21).
fn voit_les_noms(vue: &PublicationVue, user: Uuid, role: &str) -> bool {
    vue.auteur_user_id == user || matches!(role, "direction" | "admin")
}

/// Une cellule de tableur, sans formule possible.
fn cellule(x: &str) -> String {
    let x = x.replace([';', '\r', '\n'], " ");
    if x.starts_with(['=', '+', '-', '@', '\t']) {
        format!("'{x}")
    } else {
        x
    }
}

/// (nom, prénom, classe courante) des élèves donnés.
async fn identites_eleves(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    eleves: &[Uuid],
) -> Result<HashMap<Uuid, (String, String, Option<String>)>, EntDbError> {
    let rows: Vec<(Uuid, String, String, Option<String>)> = sqlx::query_as(
        "SELECT e.id, e.nom, e.prenom,
                (SELECT c.libelle FROM ent_affectation a
                   JOIN ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
                  WHERE a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id AND a.classe_id IS NOT NULL
                    AND a.date_debut <= ent_aujourdhui_etab(e.etablissement_id)
                    AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab(e.etablissement_id))
                  ORDER BY a.date_debut DESC LIMIT 1) AS classe
           FROM ent_eleve e WHERE e.etablissement_id = $1 AND e.id = ANY($2)",
    )
    .bind(etab)
    .bind(eleves)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(i, n, p, c)| (i, (n, p, c)))
        .collect())
}

/// Cibles d'une relance : (compte, élève, compte d'élève) des destinataires joignables, sollicitables, qui n'ont
/// pas lu (ou pas pris connaissance quand elle est demandée).
async fn cibles_relance(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    id: Uuid,
    prise_requise: bool,
) -> Result<Vec<(Uuid, Option<Uuid>, bool)>, EntDbError> {
    let manque = if prise_requise {
        format!("NOT {PRISE_A_JOUR}")
    } else {
        format!("NOT {LU_A_JOUR}")
    };
    let rows: Vec<(Uuid, Option<Uuid>, bool)> = sqlx::query_as(&format!(
        "SELECT DISTINCT d.user_id, d.eleve_id,
                EXISTS (SELECT 1 FROM ent_eleve_compte ec WHERE ec.etablissement_id = d.etablissement_id
                           AND ec.user_id = d.user_id) AS compte_eleve
           FROM ent_pub_destinataire d
           JOIN ent_pub_publication p ON p.etablissement_id = d.etablissement_id AND p.id = d.publication_id
           JOIN ent_pub_version v ON v.etablissement_id = p.etablissement_id AND v.publication_id = p.id
                                 AND v.numero = p.version_courante
           LEFT JOIN ent_pub_lecture l ON l.etablissement_id = p.etablissement_id AND l.publication_id = p.id
                                      AND l.user_id = d.user_id
          WHERE d.etablissement_id = $1 AND d.publication_id = $2 AND d.retire_le IS NULL
            AND {JOIGNABLE} AND {SOLLICITABLE} AND {manque}
          ORDER BY d.user_id, d.eleve_id"
    ))
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows)
}

fn empreinte_relance(id: Uuid, numero: i16, cibles: &[(Uuid, Option<Uuid>, bool)]) -> String {
    let mut h = Sha256::new();
    h.update(format!("relance|{id}|{numero}|{}", cibles.len()).as_bytes());
    for (u, e, _) in cibles {
        h.update(format!("|{u}:{}", e.map(|x| x.to_string()).unwrap_or_default()).as_bytes());
    }
    format!("{:x}", h.finalize())
}

impl PgEnt {
    /// Règle ce que le suivi attend de cette publication : prise de connaissance (avec échéance) et « information
    /// due ». Auteur seul, avant la validation : le suivi fait partie de ce que le valideur voit.
    pub async fn pub_regler_suivi_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        r: ReglagesSuivi,
    ) -> Result<PublicationVue, EntDbError> {
        self.limite_publieur(etab, user, role).await?;
        if !r.prise_connaissance_requise && r.prise_connaissance_echeance.is_some() {
            return Err(EntDbError::SaisieInvalide(
                "échéance sans prise de connaissance demandée",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let b = charger(&mut tx, etab, id, true).await?;
        if b.auteur != user {
            return Err(introuvable());
        }
        if !matches!(b.statut.as_str(), "brouillon" | "renvoyee") {
            return Err(EntDbError::ConflitDossier(
                "le suivi se règle avant la soumission : après, la publication ne change plus",
            ));
        }
        if let Some(e) = r.prise_connaissance_echeance {
            let (jour,): (NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1)")
                .bind(etab)
                .fetch_one(&mut *tx)
                .await?;
            if e < jour || (e - jour).num_days() > ECHEANCE_MAX_JOURS {
                return Err(EntDbError::SaisieInvalide(
                    "échéance : entre aujourd'hui et un an",
                ));
            }
        }
        sqlx::query(
            "UPDATE ent_pub_publication
                SET prise_connaissance_requise = $3, prise_connaissance_echeance = $4, information_due = $5,
                    modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(r.prise_connaissance_requise)
        .bind(r.prise_connaissance_echeance)
        .bind(r.information_due)
        .execute(&mut *tx)
        .await?;
        let motif = format!(
            "prise de connaissance : {} ; information due : {}",
            if r.prise_connaissance_requise {
                "oui"
            } else {
                "non"
            },
            if r.information_due { "oui" } else { "non" }
        );
        journal_pub(&mut tx, etab, id, "suivi_regle", user, Some(&motif)).await?;
        tx.commit().await?;
        self.pub_vue(etab, id).await
    }

    /// Geste du destinataire : « j'ai pris connaissance » de la version courante. Horodaté, avec l'empreinte de la
    /// version ; idempotent tant qu'aucune correction de fond n'a suivi.
    pub async fn pub_prendre_connaissance_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<PriseConnaissance, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let ok: Option<(i32, bool, String)> = sqlx::query_as(&format!(
            "SELECT p.version_courante, p.prise_connaissance_requise, v.empreinte
               FROM ent_pub_destinataire d
               JOIN ent_pub_publication p ON p.etablissement_id = d.etablissement_id AND p.id = d.publication_id
                                         AND p.statut = 'publiee'
               JOIN ent_pub_version v ON v.etablissement_id = p.etablissement_id AND v.publication_id = p.id
                                     AND v.numero = p.version_courante
              WHERE d.etablissement_id = $1 AND d.user_id = $2 AND d.publication_id = $4 AND d.retire_le IS NULL
                AND {}
              LIMIT 1",
            crate::publications::CONDITION_LIEN
        ))
        .bind(etab)
        .bind(user)
        .bind(role)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        let (version, requise, empreinte) = ok.ok_or_else(introuvable)?;
        if !requise {
            return Err(EntDbError::ConflitDossier(
                "aucune prise de connaissance n'est demandée pour cette information",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_pub_lecture
                 (etablissement_id, publication_id, user_id, lu_le, version_numero,
                  pris_connaissance_le, pris_connaissance_empreinte, pris_connaissance_version)
             VALUES ($1,$2,$3, ent_aujourdhui_etab($1), $4, now(), $5, $4)
             ON CONFLICT (etablissement_id, publication_id, user_id)
             DO UPDATE SET lu_le = EXCLUDED.lu_le, version_numero = EXCLUDED.version_numero,
                           pris_connaissance_le = EXCLUDED.pris_connaissance_le,
                           pris_connaissance_empreinte = EXCLUDED.pris_connaissance_empreinte,
                           pris_connaissance_version = EXCLUDED.pris_connaissance_version
              WHERE ent_pub_lecture.pris_connaissance_version IS NULL
                 OR ent_pub_lecture.pris_connaissance_version < COALESCE(
                        (SELECT max(vf.numero) FROM ent_pub_version vf WHERE vf.etablissement_id = $1
                            AND vf.publication_id = $2 AND vf.type_correction = 'fond'), 1)",
        )
        .bind(etab)
        .bind(id)
        .bind(user)
        .bind(version)
        .bind(&empreinte)
        .execute(&mut *tx)
        .await?;
        let (pris_le,): (DateTime<Utc>,) = sqlx::query_as(
            "SELECT pris_connaissance_le FROM ent_pub_lecture
              WHERE etablissement_id = $1 AND publication_id = $2 AND user_id = $3",
        )
        .bind(etab)
        .bind(id)
        .bind(user)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(PriseConnaissance {
            publication_id: id,
            version,
            pris_le,
        })
    }

    /// Suivi d'une publication : auteur, et détenteur du droit de portée établissement (direction). Jamais un
    /// brouillon d'autrui ; un auteur limité ne suit que les siennes.
    pub async fn pub_suivi_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<SuiviPublication, EntDbError> {
        let (vue, limite) = self.pub_visible(etab, user, role, id).await?;
        if !matches!(
            vue.statut.as_str(),
            "publiee" | "expiree" | "retiree" | "archivee"
        ) {
            return Err(EntDbError::ConflitDossier(
                "la publication n'est pas encore publiée : pas de suivi",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lignes: Vec<LigneSuivi> = sqlx::query_as(&sql_lignes(""))
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
        let familles = vue.public_vise != "personnels";
        let prise_requise = vue.prise_connaissance_requise;
        let mut s = SuiviPublication {
            publication_id: id,
            titre: vue.titre.clone(),
            statut: vue.statut.clone(),
            version: vue.version,
            public_vise: vue.public_vise.clone(),
            mode: if familles { "familles" } else { "personnels" }.into(),
            prise_requise,
            prise_echeance: vue.prise_connaissance_echeance,
            nb_comptes: 0,
            nb_comptes_lus: 0,
            nb_comptes_prise: 0,
            nb_eleves: 0,
            touches: 0,
            pleinement: 0,
            non_touches: 0,
            nb_relances: vue.nb_relances,
            relances_max: RELANCES_MAX,
            relance_possible: false,
            relance_refus: None,
            canal_alternatif_propose: false,
            classes: vec![],
            non_touches_liste: vec![],
            sans_prise: vec![],
            preuve_disponible: !familles && prise_requise && voit_les_noms(&vue, user, role),
        };
        // Un personnel parti ou suspendu ne compte plus parmi ceux qu'on attend.
        let lignes: Vec<LigneSuivi> = lignes
            .into_iter()
            .filter(|l| familles || l.joignable)
            .collect();
        let comptes: BTreeSet<Uuid> = lignes.iter().map(|l| l.user_id).collect();
        s.nb_comptes = comptes.len() as i64;
        let lus: BTreeSet<Uuid> = lignes.iter().filter(|l| l.lu).map(|l| l.user_id).collect();
        s.nb_comptes_lus = lus.len() as i64;
        let pris: BTreeSet<Uuid> = lignes
            .iter()
            .filter(|l| l.prise)
            .map(|l| l.user_id)
            .collect();
        s.nb_comptes_prise = pris.len() as i64;

        if familles {
            // Par élève : destinataires joignables, dont lecteurs.
            let mut par_eleve: BTreeMap<Uuid, (i64, i64)> = BTreeMap::new();
            for l in lignes.iter().filter(|l| l.eleve_id.is_some()) {
                let e = par_eleve
                    .entry(l.eleve_id.unwrap_or_default())
                    .or_insert((0, 0));
                if l.joignable {
                    e.0 += 1;
                    if l.lu {
                        e.1 += 1;
                    }
                }
            }
            if let Some(permis) = &limite {
                par_eleve.retain(|e, _| permis.contains(e));
            }
            let ids: Vec<Uuid> = par_eleve.keys().copied().collect();
            let idents = identites_eleves(&mut tx, etab, &ids).await?;
            let mut classes: BTreeMap<String, SuiviClasse> = BTreeMap::new();
            for (e, (n, lu)) in &par_eleve {
                let touche = *lu >= 1;
                let plein = *n >= 1 && lu == n;
                let (nom, prenom, classe) = idents.get(e).cloned().unwrap_or_default();
                let libelle = classe.clone().unwrap_or_else(|| "Sans classe".to_string());
                let c = classes.entry(libelle.clone()).or_insert(SuiviClasse {
                    classe: libelle,
                    nb_eleves: 0,
                    touches: 0,
                    pleinement: 0,
                    non_touches: 0,
                });
                c.nb_eleves += 1;
                s.nb_eleves += 1;
                if touche {
                    c.touches += 1;
                    s.touches += 1;
                } else {
                    c.non_touches += 1;
                    s.non_touches += 1;
                    s.non_touches_liste.push(EleveNonTouche {
                        eleve_id: *e,
                        nom,
                        prenom,
                        classe,
                        joignable: *n >= 1,
                    });
                }
                if plein {
                    c.pleinement += 1;
                    s.pleinement += 1;
                }
            }
            s.classes = classes.into_values().collect();
            s.non_touches_liste.sort_by(|a, b| {
                (
                    a.classe.clone(),
                    a.nom.to_lowercase(),
                    a.prenom.to_lowercase(),
                )
                    .cmp(&(
                        b.classe.clone(),
                        b.nom.to_lowercase(),
                        b.prenom.to_lowercase(),
                    ))
            });
        } else if s.preuve_disponible {
            // Note de service à prise de connaissance : seul cas nominatif pour les personnels (R-PB21).
            let manquants: Vec<Uuid> = comptes.difference(&pris).copied().collect();
            let rows: Vec<(Uuid, Option<String>)> = sqlx::query_as(
                "SELECT id, display_name FROM ent_user WHERE id = ANY($1) ORDER BY display_name NULLS LAST, id",
            )
            .bind(&manquants)
            .fetch_all(&mut *tx)
            .await?;
            s.sans_prise = rows
                .into_iter()
                .map(|(user_id, nom)| PersonneSansPrise {
                    user_id,
                    nom: nom.unwrap_or_else(|| "Compte sans nom".into()),
                })
                .collect();
        }
        // Relance : possible ou, sinon, pourquoi.
        s.relance_refus = refus_relance(&mut tx, etab, id, &vue.statut, vue.nb_relances)
            .await?
            .map(String::from);
        if s.relance_refus.is_none() {
            let cibles = cibles_relance(&mut tx, etab, id, prise_requise).await?;
            if cibles.is_empty() {
                s.relance_refus = Some("plus aucun non-lecteur joignable à relancer".into());
            }
        }
        s.relance_possible =
            s.relance_refus.is_none() && limite.is_none_or(|_| vue.auteur_user_id == user);
        if !s.relance_possible && s.relance_refus.is_none() {
            s.relance_refus = Some("seul l'auteur ou la direction relance".into());
        }
        s.canal_alternatif_propose =
            vue.nb_relances >= RELANCES_MAX && s.non_touches > 0 && familles;
        tx.commit().await?;
        Ok(s)
    }

    /// **Preuve de diffusion** d'une consigne aux personnels (ANN-174) : qui l'a reçue, lue, et en a pris connaissance.
    /// Réservée à l'auteur et à la direction, et journalisée. Seulement si la prise de connaissance était demandée : hors
    /// de ce cas, aucun suivi nominatif des personnels (R-PB21). Une prise faite avant une correction de fond ne vaut plus.
    pub async fn pub_preuve_csv_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<String, EntDbError> {
        let (vue, _) = self.pub_visible(etab, user, role, id).await?;
        if vue.public_vise != "personnels" || !voit_les_noms(&vue, user, role) {
            return Err(introuvable());
        }
        if !vue.prise_connaissance_requise {
            return Err(EntDbError::ConflitDossier(
                "aucune prise de connaissance n'était demandée : pas de suivi nominatif",
            ));
        }
        if matches!(
            vue.statut.as_str(),
            "brouillon" | "renvoyee" | "soumise" | "validee" | "programmee"
        ) {
            return Err(EntDbError::ConflitDossier(
                "la publication n'est pas encore publiée : pas de preuve de diffusion",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lignes: Vec<LignePreuve> = sqlx::query_as(&format!(
            "SELECT u.display_name AS nom, m.role AS profil,
                    ent_acces_ouvert(d.user_id, d.etablissement_id) AS present,
                    CASE WHEN {LU_A_JOUR} THEN l.lu_le END AS lu_le,
                    CASE WHEN {PRISE_A_JOUR} THEN l.pris_connaissance_le AT TIME ZONE ent_internat_fuseau($1) END AS pris_le
               FROM ent_pub_destinataire d
               JOIN ent_pub_publication p ON p.etablissement_id = d.etablissement_id AND p.id = d.publication_id
               JOIN ent_user u ON u.id = d.user_id
               LEFT JOIN ent_membership m ON m.user_id = d.user_id AND m.etablissement_id = d.etablissement_id
               LEFT JOIN ent_pub_lecture l ON l.etablissement_id = d.etablissement_id
                    AND l.publication_id = d.publication_id AND l.user_id = d.user_id
              WHERE d.etablissement_id = $1 AND d.publication_id = $2 AND d.retire_le IS NULL
              ORDER BY u.display_name NULLS LAST, u.id"
        ))
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        let (publiee_le,): (Option<NaiveDate>,) = sqlx::query_as(
            "SELECT (publiee_le AT TIME ZONE ent_internat_fuseau($1))::date FROM ent_pub_publication WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        journal_pub(&mut tx, etab, id, "preuve_exportee", user, None).await?;
        tx.commit().await?;
        let jour = |d: Option<NaiveDate>| {
            d.map(|d| d.format("%d/%m/%Y").to_string())
                .unwrap_or_default()
        };
        let mut csv = format!(
            "\u{feff}titre;{}\r\npubliee_le;{}\r\nversion;{}\r\nnom;profil;acces;lu_le;pris_connaissance_le\r\n",
            cellule(&vue.titre),
            jour(publiee_le),
            vue.version,
        );
        for l in lignes {
            csv.push_str(&format!(
                "{};{};{};{};{}\r\n",
                cellule(l.nom.as_deref().unwrap_or("Compte sans nom")),
                cellule(l.profil.as_deref().unwrap_or_default()),
                if l.present { "ouvert" } else { "fermé" },
                jour(l.lu_le),
                l.pris_le
                    .map(|d| d.format("%d/%m/%Y %H:%M").to_string())
                    .unwrap_or_default()
            ));
        }
        Ok(csv)
    }

    /// Aperçu de la relance : qui serait relancé, et l'empreinte à confirmer.
    pub async fn pub_relance_apercu_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ApercuRelance, EntDbError> {
        let (vue, _) = self.pub_relanceur(etab, user, role, id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        if let Some(m) = refus_relance(&mut tx, etab, id, &vue.statut, vue.nb_relances).await? {
            return Err(EntDbError::ConflitDossier(m));
        }
        let cibles = cibles_relance(&mut tx, etab, id, vue.prise_connaissance_requise).await?;
        if cibles.is_empty() {
            return Err(EntDbError::SaisieInvalide(
                "plus aucun non-lecteur joignable à relancer",
            ));
        }
        let numero = vue.nb_relances + 1;
        let users: BTreeSet<Uuid> = cibles.iter().map(|c| c.0).collect();
        let eleves: BTreeSet<Uuid> = cibles.iter().filter_map(|c| c.1).collect();
        Ok(ApercuRelance {
            publication_id: id,
            numero,
            relances_max: RELANCES_MAX,
            nb_destinataires: users.len(),
            nb_eleves: eleves.len(),
            empreinte: empreinte_relance(id, numero, &cibles),
        })
    }

    /// Relance aux seuls non-lecteurs : refusée si les cibles ont changé depuis l'aperçu, si deux relances ont déjà
    /// été faites, ou si une relance est déjà partie aujourd'hui.
    pub async fn pub_relancer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        conf: ConfirmationPublication,
    ) -> Result<RelanceFaite, EntDbError> {
        self.pub_relanceur(etab, user, role, id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // Le verrou de la ligne sérialise deux relances simultanées : la seconde voit le compteur déjà avancé.
        let b = charger(&mut tx, etab, id, true).await?;
        let (nb, requise): (i16, bool) = sqlx::query_as(
            "SELECT nb_relances, prise_connaissance_requise FROM ent_pub_publication
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if let Some(m) = refus_relance(&mut tx, etab, id, &b.statut, nb).await? {
            return Err(EntDbError::ConflitDossier(m));
        }
        let cibles = cibles_relance(&mut tx, etab, id, requise).await?;
        let numero = nb + 1;
        let users: BTreeSet<Uuid> = cibles.iter().map(|c| c.0).collect();
        if cibles.is_empty() {
            return Err(EntDbError::SaisieInvalide(
                "plus aucun non-lecteur joignable à relancer",
            ));
        }
        if conf.empreinte != empreinte_relance(id, numero, &cibles)
            || conf.nb_destinataires != users.len()
        {
            return Err(EntDbError::ConflitDossier(
                "les destinataires à relancer ont changé depuis l'aperçu : refaire l'aperçu",
            ));
        }
        sqlx::query(
            "UPDATE ent_pub_publication SET nb_relances = $3, derniere_relance_le = now(), modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(numero)
        .execute(&mut *tx)
        .await?;
        let motif = format!("relance {numero}/{RELANCES_MAX} : {} comptes", users.len());
        journal_pub(&mut tx, etab, id, "relancee", user, Some(&motif)).await?;
        let evt = crate::accords_service::publier_evt(
            &mut tx,
            etab,
            types_pub_an3::PUBLICATION_RELANCEE,
            id,
            None,
            user,
            serde_json::json!({ "publication_id": id, "numero": numero, "destinataires": users.len() }),
        )
        .await?;
        let maintenant = Utc::now();
        let mut vus: HashSet<Uuid> = HashSet::new();
        for (u, e, compte_eleve) in &cibles {
            if !vus.insert(*u) {
                continue;
            }
            notifier_personne(
                &mut tx,
                EnvoiAPlanifier {
                    etablissement_id: etab,
                    user_id: *u,
                    kind: "annonce",
                    titre: "Rappel : information à lire",
                    corps: "Une information de l'établissement vous attend dans l'ENT.",
                    eleve_id: *e,
                    notification_id: None,
                    source_type: "systeme",
                    source_id: id,
                    cle_dedup: format!("pubrelance:{id}:{numero}"),
                    droit_requis: if *compte_eleve || e.is_none() {
                        None
                    } else {
                        Some("lien")
                    },
                    regroupable: false,
                    canaux_voulus: &["email", "push"],
                },
                evt,
                maintenant,
            )
            .await?;
        }
        tx.commit().await?;
        Ok(RelanceFaite {
            publication_id: id,
            numero,
            relances_restantes: RELANCES_MAX - numero,
            nb_destinataires: users.len(),
        })
    }

    /// Qui relance : l'auteur, ou le détenteur du droit de portée établissement ; jamais un auteur limité pour les
    /// publications d'autrui.
    async fn pub_relanceur(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(PublicationVue, Option<HashSet<Uuid>>), EntDbError> {
        let (vue, limite) = self.pub_visible(etab, user, role, id).await?;
        if limite.is_some() && vue.auteur_user_id != user {
            return Err(introuvable());
        }
        Ok((vue, limite))
    }

    /// Familles dont au moins trois informations dues n'ont été lues par aucun responsable joignable sur les
    /// trente derniers jours (ANN-231), dans le périmètre de l'acteur. Signal interne : le nombre, jamais le contenu
    /// de ce qu'un parent a ou n'a pas lu.
    pub async fn pub_familles_non_touchees_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<FamilleNonTouchee>, EntDbError> {
        let limite = self.limite_publieur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows: Vec<(Uuid, i64)> = sqlx::query_as(&format!(
            "WITH par AS (
                SELECT d.eleve_id, d.publication_id,
                       bool_or({JOIGNABLE} AND {LU_A_JOUR}) AS touche
                  FROM ent_pub_destinataire d
                  JOIN ent_pub_publication p ON p.etablissement_id = d.etablissement_id AND p.id = d.publication_id
                  LEFT JOIN ent_pub_lecture l ON l.etablissement_id = p.etablissement_id
                                             AND l.publication_id = p.id AND l.user_id = d.user_id
                 WHERE d.etablissement_id = $1 AND d.retire_le IS NULL AND d.eleve_id IS NOT NULL
                   AND p.statut = 'publiee' AND p.information_due
                   AND p.publiee_le >= now() - make_interval(days => $2)
                 GROUP BY d.eleve_id, d.publication_id)
             SELECT eleve_id, count(*) FILTER (WHERE NOT touche) AS nb
               FROM par GROUP BY eleve_id
             HAVING count(*) FILTER (WHERE NOT touche) >= $3
              ORDER BY nb DESC, eleve_id"
        ))
        .bind(etab)
        .bind(FENETRE_FAMILLE_JOURS)
        .bind(SEUIL_FAMILLE_NON_TOUCHEE)
        .fetch_all(&mut *tx)
        .await?;
        let rows: Vec<(Uuid, i64)> = match &limite {
            Some(permis) => rows
                .into_iter()
                .filter(|(e, _)| permis.contains(e))
                .collect(),
            None => rows,
        };
        let ids: Vec<Uuid> = rows.iter().map(|r| r.0).collect();
        let idents = identites_eleves(&mut tx, etab, &ids).await?;
        tx.commit().await?;
        Ok(rows
            .into_iter()
            .map(|(e, nb)| {
                let (nom, prenom, classe) = idents.get(&e).cloned().unwrap_or_default();
                FamilleNonTouchee {
                    eleve_id: e,
                    nom,
                    prenom,
                    classe,
                    nb_informations_non_lues: nb,
                }
            })
            .collect())
    }
}

/// Pourquoi la relance n'est pas possible maintenant (`None` : elle l'est).
async fn refus_relance(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    id: Uuid,
    statut: &str,
    nb_relances: i16,
) -> Result<Option<&'static str>, EntDbError> {
    if statut != "publiee" {
        return Ok(Some(
            "seule une publication en cours d'affichage se relance",
        ));
    }
    if nb_relances >= RELANCES_MAX {
        return Ok(Some("deux relances déjà faites : proposer le papier, le courrier ou un appel de la vie scolaire"));
    }
    let (deja,): (bool,) = sqlx::query_as(
        "SELECT COALESCE((derniere_relance_le AT TIME ZONE 'Europe/Paris')::date >= ent_aujourdhui_etab(etablissement_id), false)
           FROM ent_pub_publication WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    if deja {
        return Ok(Some(
            "une relance est déjà partie aujourd'hui : attendre demain",
        ));
    }
    Ok(None)
}
