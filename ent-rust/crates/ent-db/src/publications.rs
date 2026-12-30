//! Publications de l'établissement (socle 17, lot AN1a) : brouillon, versions, critères d'audience, aperçu chiffré,
//! publication confirmée, retrait, fil du destinataire, lecture.
//!
//! * Le droit est `annonces.publier`, avec sa **portée** (PD-05) : un auteur limité à ses classes ou groupes ne vise
//!   que ses élèves, et un public hors périmètre est **refusé** (jamais réduit en silence).
//! * La publication se fait en deux temps (D8) : l'**aperçu** calcule l'audience et rend une empreinte ; la
//!   publication la **recalcule** et refuse tout écart (le public a pu changer entre-temps).
//! * L'audience résolue est écrite à la publication (`ent_pub_destinataire`) ; le fil du destinataire ne lit que ces
//!   lignes, plus, pour un responsable, le contrôle que le lien est encore **communicant** (PD-03).
//! * Notification : e-mail et push **neutres** (aucun texte, D27), le contenu reste dans l'ENT ; mise en file dans la
//!   transaction de la publication, aucun appel fournisseur dans la requête.
use std::collections::{BTreeSet, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::publication::{
    empreinte_diffusion, empreinte_version, plan_contenu, plan_creer_publication, valider_criteres,
    CreerPublication, CritereAudience, PublicVise, PublicationRefus, SensCritere,
    StatutPublication, TypeCritere, MOTIF_MAX,
};
use domain_eleve::DomainError;
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Types d'événements de la brique.
pub mod types_pub {
    pub const PUBLICATION_PUBLIEE: &str = "publication.publiee";
    pub const PUBLICATION_RETIREE: &str = "publication.retiree";
}

pub(crate) fn refus(r: PublicationRefus) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, r.0)
}

pub(crate) fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

#[derive(Debug, Clone, Serialize)]
pub struct RubriqueVue {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub ordre: i16,
    pub actif: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicationVue {
    pub id: Uuid,
    pub nature: String,
    pub statut: String,
    pub rubrique: Option<String>,
    pub titre: String,
    pub chapeau: Option<String>,
    pub corps: String,
    pub public_vise: String,
    pub importance: String,
    pub justification_importance: Option<String>,
    pub version: i32,
    pub auteur_user_id: Uuid,
    pub criteres: Vec<CritereAudience>,
    pub cree_le: DateTime<Utc>,
    pub publiee_le: Option<DateTime<Utc>>,
    pub nb_destinataires: i64,
    pub nb_lues: i64,
    /// Cycle de vie (AN1b) : ce que l'écran doit dire sans le deviner. Tous additifs.
    pub programmee_le: Option<DateTime<Utc>>,
    pub reconfirmation_requise: bool,
    pub renvoi_commentaire: Option<String>,
    pub epinglee_jusqu_au: Option<chrono::NaiveDate>,
    pub affichage_jusqu_au: Option<chrono::NaiveDate>,
    /// Un second regard a validé cette version (une publication validée ne se corrige pas seule).
    pub validee: bool,
    /// Suivi (AN3) : prise de connaissance demandée, « information due », relances déjà envoyées.
    pub prise_connaissance_requise: bool,
    pub prise_connaissance_echeance: Option<chrono::NaiveDate>,
    pub information_due: bool,
    pub nb_relances: i16,
}

/// Ce qui partirait si l'auteur confirme : chiffres et empreinte à renvoyer à la publication.
#[derive(Debug, Clone, Serialize)]
pub struct ApercuPublication {
    pub publication_id: Uuid,
    pub nb_eleves: usize,
    pub nb_destinataires: usize,
    pub nb_eleves_sans_destinataire: usize,
    pub empreinte: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ConfirmationPublication {
    pub empreinte: String,
    pub nb_destinataires: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModifierPublication {
    pub titre: String,
    #[serde(default)]
    pub chapeau: Option<String>,
    pub corps: String,
    /// Remplace les critères quand elle est fournie.
    #[serde(default)]
    pub criteres: Option<Vec<CritereAudience>>,
}

/// Une publication telle que la voit son destinataire.
#[derive(Debug, Clone, Serialize)]
pub struct PublicationFil {
    pub id: Uuid,
    pub nature: String,
    pub statut: String,
    pub version: i32,
    pub epinglee: bool,
    pub importance: String,
    pub titre: String,
    pub chapeau: Option<String>,
    pub corps: String,
    pub publiee_le: Option<DateTime<Utc>>,
    pub eleve_id: Option<Uuid>,
    pub lue: bool,
    /// Prise de connaissance (AN3) : demandée par l'auteur, faite pour cette version, échéance.
    pub prise_requise: bool,
    pub prise_faite: bool,
    pub prise_echeance: Option<NaiveDate>,
    /// ANN-175 : note de service parue pendant une absence de la personne.
    pub pendant_absence: bool,
}

pub(crate) struct Audience {
    pub(crate) eleves: Vec<Uuid>,
    pub(crate) destinataires: Vec<(Uuid, Option<Uuid>)>,
    /// Comptes d'élèves (pas de lien de responsable : pas de droit « lien » à l'envoi externe).
    pub(crate) comptes_eleves: BTreeSet<Uuid>,
    pub(crate) eleves_sans_destinataire: usize,
}

#[derive(sqlx::FromRow)]
pub(crate) struct LignePub {
    pub(crate) id: Uuid,
    nature: String,
    statut: String,
    rubrique: Option<String>,
    titre: String,
    chapeau: Option<String>,
    corps: String,
    public_vise: String,
    importance: String,
    justification_importance: Option<String>,
    version_courante: i32,
    auteur_user_id: Uuid,
    cree_le: DateTime<Utc>,
    publiee_le: Option<DateTime<Utc>>,
    nb_destinataires: i64,
    nb_lues: i64,
    programmee_le: Option<DateTime<Utc>>,
    reconfirmation_requise: bool,
    renvoi_commentaire: Option<String>,
    epinglee_jusqu_au: Option<chrono::NaiveDate>,
    affichage_jusqu_au: Option<chrono::NaiveDate>,
    validee: bool,
    prise_connaissance_requise: bool,
    prise_connaissance_echeance: Option<chrono::NaiveDate>,
    information_due: bool,
    nb_relances: i16,
}

pub(crate) const SELECT_PUB: &str = "SELECT p.id, p.nature, p.statut, r.code AS rubrique, v.titre, v.chapeau, v.corps,
        p.public_vise, p.importance, p.justification_importance, p.version_courante, p.auteur_user_id,
        p.cree_le, p.publiee_le,
        (SELECT count(*) FROM ent_pub_destinataire d WHERE d.etablissement_id = p.etablissement_id
            AND d.publication_id = p.id AND d.retire_le IS NULL) AS nb_destinataires,
        (SELECT count(*) FROM ent_pub_lecture l WHERE l.etablissement_id = p.etablissement_id
            AND l.publication_id = p.id) AS nb_lues,
        p.programmee_le, p.reconfirmation_requise, p.renvoi_commentaire, p.epinglee_jusqu_au, p.affichage_jusqu_au,
        (p.valide_par_user_id IS NOT NULL) AS validee,
        p.prise_connaissance_requise, p.prise_connaissance_echeance, p.information_due, p.nb_relances
   FROM ent_pub_publication p
   JOIN ent_pub_version v ON v.etablissement_id = p.etablissement_id AND v.publication_id = p.id
                         AND v.numero = p.version_courante
   LEFT JOIN ent_pub_rubrique r ON r.etablissement_id = p.etablissement_id AND r.id = p.rubrique_id";

#[derive(sqlx::FromRow)]
struct LigneFil {
    id: Uuid,
    nature: String,
    statut: String,
    version_courante: i32,
    epinglee: bool,
    importance: String,
    titre: String,
    chapeau: Option<String>,
    corps: String,
    publiee_le: Option<DateTime<Utc>>,
    eleve_id: Option<Uuid>,
    lue: bool,
    prise_requise: bool,
    prise_faite: bool,
    prise_echeance: Option<NaiveDate>,
    pendant_absence: bool,
}

/// Lien « communicant » (PD-03) pour un responsable : sans lui, la ligne n'est pas lisible.
/// Une lecture compte tant qu'aucune correction de fond n'a suivi la version lue (la personne relit ce qui a changé).
pub(crate) const LU_A_JOUR: &str = "(l.user_id IS NOT NULL AND COALESCE(l.version_numero, 1) >= COALESCE(
        (SELECT max(vf.numero) FROM ent_pub_version vf WHERE vf.etablissement_id = p.etablissement_id
            AND vf.publication_id = p.id AND vf.type_correction = 'fond'), 1))";

/// Prise de connaissance valable : faite pour une version qui n'a pas été suivie d'une correction de fond.
pub(crate) const PRISE_A_JOUR: &str = "(l.pris_connaissance_version IS NOT NULL AND l.pris_connaissance_version >= COALESCE(
        (SELECT max(vf.numero) FROM ent_pub_version vf WHERE vf.etablissement_id = p.etablissement_id
            AND vf.publication_id = p.id AND vf.type_correction = 'fond'), 1))";

pub(crate) const CONDITION_LIEN: &str = "(d.eleve_id IS NULL OR $3 <> 'parent' OR EXISTS (
        SELECT 1 FROM ent_eleve_lien_annonces c
         WHERE c.etablissement_id = d.etablissement_id AND c.eleve_id = d.eleve_id AND c.user_id = d.user_id))";

pub(crate) fn vue_de(l: LignePub, criteres: Vec<CritereAudience>) -> PublicationVue {
    PublicationVue {
        id: l.id,
        nature: l.nature,
        statut: l.statut,
        rubrique: l.rubrique,
        titre: l.titre,
        chapeau: l.chapeau,
        corps: l.corps,
        public_vise: l.public_vise,
        importance: l.importance,
        justification_importance: l.justification_importance,
        version: l.version_courante,
        auteur_user_id: l.auteur_user_id,
        criteres,
        cree_le: l.cree_le,
        publiee_le: l.publiee_le,
        nb_destinataires: l.nb_destinataires,
        nb_lues: l.nb_lues,
        programmee_le: l.programmee_le,
        reconfirmation_requise: l.reconfirmation_requise,
        renvoi_commentaire: l.renvoi_commentaire,
        epinglee_jusqu_au: l.epinglee_jusqu_au,
        affichage_jusqu_au: l.affichage_jusqu_au,
        validee: l.validee,
        prise_connaissance_requise: l.prise_connaissance_requise,
        prise_connaissance_echeance: l.prise_connaissance_echeance,
        information_due: l.information_due,
        nb_relances: l.nb_relances,
    }
}

pub(crate) async fn criteres_de(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    publication: Uuid,
) -> Result<Vec<CritereAudience>, EntDbError> {
    let rows: Vec<(String, String, Option<Uuid>)> = sqlx::query_as(
        "SELECT sens, type, COALESCE(niveau_id, classe_id, groupe_id, mission_type_id, equipe_id)
           FROM ent_pub_audience_critere
          WHERE etablissement_id = $1 AND publication_id = $2 ORDER BY type, cree_le, id",
    )
    .bind(etab)
    .bind(publication)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(sens, type_, cible_id)| {
            Some(CritereAudience {
                sens: SensCritere::parse(&sens)?,
                type_: TypeCritere::parse(&type_)?,
                cible_id,
            })
        })
        .collect())
}

pub(crate) async fn ecrire_criteres(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    publication: Uuid,
    criteres: &[CritereAudience],
) -> Result<(), EntDbError> {
    sqlx::query(
        "DELETE FROM ent_pub_audience_critere WHERE etablissement_id = $1 AND publication_id = $2",
    )
    .bind(etab)
    .bind(publication)
    .execute(&mut *conn)
    .await?;
    for c in criteres {
        let mission = c.cible_id.filter(|_| c.type_ == TypeCritere::Mission);
        let equipe = c.cible_id.filter(|_| c.type_ == TypeCritere::Equipe);
        let (niveau, classe, groupe) = match c.type_ {
            TypeCritere::Niveau => (c.cible_id, None, None),
            TypeCritere::Classe => (None, c.cible_id, None),
            TypeCritere::Groupe => (None, None, c.cible_id),
            TypeCritere::Mission | TypeCritere::Equipe => (None, None, None),
            TypeCritere::Etablissement
            | TypeCritere::DemiPensionnaires
            | TypeCritere::Internes
            | TypeCritere::Externes
            | TypeCritere::Enseignants
            | TypeCritere::VieScolaire
            | TypeCritere::Administratifs
            | TypeCritere::Direction
            | TypeCritere::Sante
            | TypeCritere::AutresPersonnels => (None, None, None),
        };
        sqlx::query(
            "INSERT INTO ent_pub_audience_critere (id, etablissement_id, publication_id, sens, type, niveau_id, classe_id, groupe_id,
                                                   mission_type_id, equipe_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(publication)
        .bind(c.sens.as_str())
        .bind(c.type_.as_str())
        .bind(niveau)
        .bind(classe)
        .bind(groupe)
        .bind(mission)
        .bind(equipe)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Les cibles existent dans l'établissement ; un auteur limité ne vise que des classes ou des groupes.
pub(crate) async fn verifier_criteres(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    criteres: &[CritereAudience],
    limite: &Option<HashSet<Uuid>>,
) -> Result<(), EntDbError> {
    valider_criteres(criteres).map_err(refus)?;
    for c in criteres {
        let table = match c.type_ {
            TypeCritere::Etablissement
            | TypeCritere::DemiPensionnaires
            | TypeCritere::Internes
            | TypeCritere::Externes
            | TypeCritere::Enseignants
            | TypeCritere::VieScolaire
            | TypeCritere::Administratifs
            | TypeCritere::Direction
            | TypeCritere::Sante
            | TypeCritere::AutresPersonnels => {
                if limite.is_some() {
                    return Err(EntDbError::Forbidden);
                }
                continue;
            }
            TypeCritere::Niveau => {
                if limite.is_some() {
                    return Err(EntDbError::Forbidden);
                }
                "ent_niveau"
            }
            TypeCritere::Classe => "ent_classe",
            TypeCritere::Groupe => "ent_groupe",
            TypeCritere::Mission | TypeCritere::Equipe => {
                if limite.is_some() {
                    return Err(EntDbError::Forbidden);
                }
                // Types de mission : ceux de l'établissement ou du catalogue commun. Équipes : jamais les
                // confidentielles (viser une équipe en révélerait l'existence).
                let sql = if c.type_ == TypeCritere::Mission {
                    "SELECT count(*) FROM ent_mission_type
                      WHERE (etablissement_id = $1 OR etablissement_id IS NULL) AND id = $2"
                } else {
                    "SELECT count(*) FROM ent_equipe WHERE etablissement_id = $1 AND id = $2 AND NOT confidentielle"
                };
                let (n,): (i64,) = sqlx::query_as(sql)
                    .bind(etab)
                    .bind(c.cible_id)
                    .fetch_one(&mut *conn)
                    .await?;
                if n == 0 {
                    return Err(EntDbError::SaisieInvalide(
                        "cible inconnue dans cet établissement",
                    ));
                }
                continue;
            }
        };
        let (n,): (i64,) = sqlx::query_as(&format!(
            "SELECT count(*) FROM {table} WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(c.cible_id)
        .fetch_one(&mut *conn)
        .await?;
        if n == 0 {
            return Err(EntDbError::SaisieInvalide(
                "cible inconnue dans cet établissement",
            ));
        }
    }
    Ok(())
}

async fn eleves_des_criteres(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    criteres: &[CritereAudience],
    sens: SensCritere,
    jour: NaiveDate,
) -> Result<BTreeSet<Uuid>, EntDbError> {
    let mut out = BTreeSet::new();
    for c in criteres.iter().filter(|c| c.sens == sens) {
        let cibles: Vec<Uuid> = c.cible_id.into_iter().collect();
        out.extend(
            crate::campagnes::eleves_de_audience(conn, etab, c.type_.as_str(), &cibles, jour)
                .await?,
        );
    }
    Ok(out)
}

/// Audience résolue : élèves (inclusions − exclusions), puis comptes à informer. Hors périmètre de l'auteur : refus.
pub(crate) async fn resoudre_audience_pub(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    criteres: &[CritereAudience],
    public: PublicVise,
    limite: &Option<HashSet<Uuid>>,
) -> Result<Audience, EntDbError> {
    if public == PublicVise::Personnels {
        // Le périmètre d'un auteur limité porte sur des élèves : il ne vise jamais les personnels.
        if limite.is_some() {
            return Err(EntDbError::Forbidden);
        }
        return audience_personnels(conn, etab, criteres).await;
    }
    let (jour,): (NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(&mut *conn)
        .await?;
    let inclus = eleves_des_criteres(conn, etab, criteres, SensCritere::Inclure, jour).await?;
    let exclus = eleves_des_criteres(conn, etab, criteres, SensCritere::Exclure, jour).await?;
    let eleves: Vec<Uuid> = inclus.difference(&exclus).copied().collect();
    if let Some(permis) = limite {
        if eleves.iter().any(|e| !permis.contains(e)) {
            return Err(EntDbError::Forbidden);
        }
    }
    let mut destinataires: BTreeSet<(Uuid, Option<Uuid>)> = BTreeSet::new();
    let mut comptes_eleves = BTreeSet::new();
    let mut avec_destinataire: HashSet<Uuid> = HashSet::new();
    if !eleves.is_empty() {
        if public.touche_responsables() {
            let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
                "SELECT DISTINCT l.user_id, l.eleve_id
                   FROM ent_eleve_lien_annonces_sollicitable l
                   JOIN ent_membership m ON m.user_id = l.user_id AND m.etablissement_id = l.etablissement_id
                  WHERE l.etablissement_id = $1 AND l.eleve_id = ANY($2)
                    AND l.user_id IS NOT NULL AND l.autorite_parentale AND m.role = 'parent'",
            )
            .bind(etab)
            .bind(&eleves)
            .fetch_all(&mut *conn)
            .await?;
            for (u, e) in rows {
                destinataires.insert((u, Some(e)));
                avec_destinataire.insert(e);
            }
        }
        // Un élève majeur reçoit en son nom même si le public visé est « responsables » (PD-07).
        let majeurs = if public.touche_eleves() {
            HashSet::new()
        } else {
            crate::documents_coffre::majeurs_parmi(conn, etab, &eleves, jour).await?
        };
        let cibles: Vec<Uuid> = if public.touche_eleves() {
            eleves.clone()
        } else {
            majeurs.into_iter().collect()
        };
        if !cibles.is_empty() {
            let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
                "SELECT user_id, eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = ANY($2)",
            )
            .bind(etab)
            .bind(&cibles)
            .fetch_all(&mut *conn)
            .await?;
            for (u, e) in rows {
                destinataires.insert((u, Some(e)));
                comptes_eleves.insert(u);
                avec_destinataire.insert(e);
            }
        }
    }
    let sans = eleves
        .iter()
        .filter(|e| !avec_destinataire.contains(e))
        .count();
    Ok(Audience {
        eleves,
        destinataires: destinataires.into_iter().collect(),
        comptes_eleves,
        eleves_sans_destinataire: sans,
    })
}

/// Les comptes du personnel désignés par les critères (inclusions − exclusions). Sans élève : chacun est informé en son
/// nom. L'accès est relu à chaque calcul : un compte suspendu, fermé ou arrivé à sa date de fin n'est pas destinataire.
async fn audience_personnels(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    criteres: &[CritereAudience],
) -> Result<Audience, EntDbError> {
    let comptes: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT user_id, role FROM ent_membership WHERE etablissement_id = $1 AND ent_acces_ouvert(user_id, etablissement_id)")
            .bind(etab)
            .fetch_all(&mut *conn)
            .await?;
    // Membres des missions et équipes visées, au jour de la résolution.
    let mut membres: HashSet<(bool, Uuid)> = HashSet::new();
    for c in criteres.iter().filter(|c| c.type_.est_cible_personnel()) {
        let sql = if c.type_ == TypeCritere::Mission {
            "SELECT p.user_id FROM ent_mission m
               JOIN ent_agent a ON a.etablissement_id = m.etablissement_id AND a.id = m.agent_id
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE m.etablissement_id = $1 AND m.type_id = $2 AND m.annule_le IS NULL AND p.user_id IS NOT NULL
                AND m.du <= ent_aujourdhui_etab($1) AND (m.au IS NULL OR m.au >= ent_aujourdhui_etab($1))"
        } else {
            "SELECT p.user_id FROM ent_equipe_membre m
               JOIN ent_agent a ON a.etablissement_id = m.etablissement_id AND a.id = m.agent_id
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE m.etablissement_id = $1 AND m.equipe_id = $2 AND p.user_id IS NOT NULL
                AND m.du <= ent_aujourdhui_etab($1) AND (m.au IS NULL OR m.au >= ent_aujourdhui_etab($1))"
        };
        let ids: Vec<(Uuid,)> = sqlx::query_as(sql)
            .bind(etab)
            .bind(c.cible_id)
            .fetch_all(&mut *conn)
            .await?;
        membres.extend(
            ids.into_iter()
                .map(|(u,)| (c.sens == SensCritere::Inclure, u)),
        );
    }
    let vise = |user: Uuid, role: &str, sens: SensCritere| {
        membres.contains(&(sens == SensCritere::Inclure, user))
            || criteres
                .iter()
                .any(|c| c.sens == sens && c.type_.couvre_profil(role))
    };
    let destinataires: BTreeSet<(Uuid, Option<Uuid>)> = comptes
        .into_iter()
        .filter(|(u, role)| {
            !matches!(role.as_str(), "parent" | "eleve")
                && vise(*u, role, SensCritere::Inclure)
                && !vise(*u, role, SensCritere::Exclure)
        })
        .map(|(u, _)| (u, None))
        .collect();
    Ok(Audience {
        eleves: Vec::new(),
        destinataires: destinataires.into_iter().collect(),
        comptes_eleves: Default::default(),
        eleves_sans_destinataire: 0,
    })
}

async fn annee_courante(conn: &mut sqlx::PgConnection, etab: Uuid) -> Result<Uuid, EntDbError> {
    let (jour,): (NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(&mut *conn)
        .await?;
    let r: Option<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1
          ORDER BY (date_debut <= $2 AND date_fin >= $2) DESC, date_debut DESC LIMIT 1",
    )
    .bind(etab)
    .bind(jour)
    .fetch_optional(&mut *conn)
    .await?;
    r.map(|(i,)| i).ok_or(EntDbError::ConflitDossier(
        "aucune année scolaire dans l'établissement",
    ))
}

pub(crate) async fn journal_pub(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    publication: Uuid,
    acte: &str,
    acteur: Uuid,
    motif: Option<&str>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_pub_journal (id, etablissement_id, publication_id, acte, acteur_user_id, motif)
         VALUES ($1,$2,$3,$4,$5,$6)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(publication)
    .bind(acte)
    .bind(acteur)
    .bind(motif)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Brouillon lisible par son seul auteur : (nature, public, version courante, empreinte de la version).
pub(crate) struct Brouillon {
    pub(crate) public: PublicVise,
    pub(crate) version: i32,
    pub(crate) empreinte: String,
    pub(crate) statut: String,
    pub(crate) auteur: Uuid,
    /// Programmée dont l'audience a varié : attend une reconfirmation de l'auteur.
    pub(crate) reconfirmation: bool,
    pub(crate) valide_par: Option<Uuid>,
}

pub(crate) async fn charger(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<Brouillon, EntDbError> {
    let sql = format!(
        "SELECT p.public_vise, p.version_courante, v.empreinte, p.statut, p.auteur_user_id,
                p.reconfirmation_requise, p.valide_par_user_id
           FROM ent_pub_publication p
           JOIN ent_pub_version v ON v.etablissement_id = p.etablissement_id AND v.publication_id = p.id
                                 AND v.numero = p.version_courante
          WHERE p.etablissement_id = $1 AND p.id = $2{}",
        if verrou { " FOR UPDATE OF p" } else { "" }
    );
    let r: Option<(String, i32, String, String, Uuid, bool, Option<Uuid>)> = sqlx::query_as(&sql)
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;
    let (public, version, empreinte, statut, auteur, reconfirmation, valide_par) =
        r.ok_or_else(introuvable)?;
    Ok(Brouillon {
        public: PublicVise::parse(&public).ok_or(EntDbError::ConflitDossier("public inconnu"))?,
        version,
        empreinte,
        statut,
        auteur,
        reconfirmation,
        valide_par,
    })
}

/// Natures à circuit propre (AN8) : une publication de représentants ne passe jamais par les routes du personnel
/// (même si son auteur est aussi agent) ; une information de partenaire ne part pas sans second regard, dispense
/// de la direction comprise.
pub(crate) async fn exiger_circuit_ordinaire(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    id: Uuid,
    diffusion: bool,
) -> Result<(), EntDbError> {
    let (nature, validee): (String, bool) = sqlx::query_as(
        "SELECT nature, valide_par_user_id IS NOT NULL FROM ent_pub_publication WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_one(conn)
    .await?;
    if nature == "representants" {
        return Err(EntDbError::ConflitDossier(
            "une publication de représentants se gère depuis la page des représentants",
        ));
    }
    if diffusion && nature == "partenaire" && !validee {
        return Err(EntDbError::ConflitDossier(
            "une information de partenaire se soumet à validation avant de partir",
        ));
    }
    Ok(())
}

/// Diffusion : écrit l'audience résolue, passe la publication à « publiée », journalise, émet l'événement et met en
/// file les avis neutres (aucun texte, D27). Partagée par la publication confirmée et la publication programmée.
pub(crate) async fn diffuser(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    id: Uuid,
    version: i32,
    user: Uuid,
    a: &Audience,
) -> Result<usize, EntDbError> {
    let nb_users = a
        .destinataires
        .iter()
        .map(|(u, _)| *u)
        .collect::<BTreeSet<Uuid>>()
        .len();
    for (u, e) in &a.destinataires {
        sqlx::query(
            "INSERT INTO ent_pub_destinataire (id, etablissement_id, publication_id, user_id, eleve_id)
             VALUES ($1,$2,$3,$4,$5) ON CONFLICT DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(u)
        .bind(e)
        .execute(&mut **tx)
        .await?;
    }
    sqlx::query(
        "UPDATE ent_pub_publication SET statut = 'publiee', publiee_le = now(), publiee_par_user_id = $3, modifie_le = now(),
                reconfirmation_requise = false
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .bind(user)
    .execute(&mut **tx)
    .await?;
    journal_pub(tx, etab, id, "publiee", user, None).await?;
    let (titre,): (String,) = sqlx::query_as(
        "SELECT titre FROM ent_pub_version WHERE etablissement_id = $1 AND publication_id = $2 AND numero = $3",
    )
    .bind(etab)
    .bind(id)
    .bind(version)
    .fetch_one(&mut **tx)
    .await?;
    crate::accords_service::publier_evt(
        tx,
        etab,
        types_pub::PUBLICATION_PUBLIEE,
        id,
        None,
        user,
        serde_json::json!({ "publication_id": id, "destinataires": nb_users }),
    )
    .await?;
    let maintenant = Utc::now();
    let (ordinaire,): (bool,) = sqlx::query_as(
        "SELECT importance = 'normale' AND NOT information_due FROM ent_pub_publication
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_one(&mut **tx)
    .await?;
    let users: Vec<Uuid> = a.destinataires.iter().map(|(u, _)| *u).collect();
    let satures = if ordinaire {
        crate::publications_an6::hors_budget(tx, etab, id, &users).await?
    } else {
        Default::default()
    };
    let mut vus: BTreeSet<Uuid> = BTreeSet::new();
    // Une information de partenaire s'affiche sans avis (socle 17, §7).
    let (nature,): (String,) = sqlx::query_as(
        "SELECT nature FROM ent_pub_publication WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_one(&mut **tx)
    .await?;
    let avises: &[(Uuid, Option<Uuid>)] = if nature == "partenaire" {
        &[]
    } else {
        &a.destinataires
    };
    for (u, e) in avises {
        if !vus.insert(*u) || satures.contains(u) {
            continue;
        }
        let compte_eleve = a.comptes_eleves.contains(u);
        notifier_personne(
            tx,
            EnvoiAPlanifier {
                etablissement_id: etab,
                user_id: *u,
                kind: "annonce",
                titre: &titre,
                corps: "Information de l'établissement, à lire dans l'ENT.",
                eleve_id: *e,
                notification_id: None,
                source_type: "systeme",
                source_id: id,
                cle_dedup: format!("pub:{id}"),
                // Le lien n'est relu que pour un responsable ; un personnel est destinataire en son nom.
                droit_requis: if compte_eleve || e.is_none() {
                    None
                } else {
                    Some("lien")
                },
                regroupable: false,
                canaux_voulus: &["email", "push"],
            },
            id,
            maintenant,
        )
        .await?;
    }
    crate::publications_an6::regrouper_au_soir(tx, etab, id, maintenant).await?;
    Ok(nb_users)
}

impl PgEnt {
    pub(crate) async fn pub_vue(&self, etab: Uuid, id: Uuid) -> Result<PublicationVue, EntDbError> {
        let mut conn = TenantTx::begin(self.pool(), etab).await?;
        let l: Option<LignePub> = sqlx::query_as(&format!(
            "{SELECT_PUB} WHERE p.etablissement_id = $1 AND p.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;
        let l = l.ok_or_else(introuvable)?;
        let criteres = criteres_de(&mut conn, etab, id).await?;
        Ok(vue_de(l, criteres))
    }

    /// Une publication d'un auteur limité n'est visible que par lui ; un auteur établissement voit tout (hors brouillons
    /// d'autrui, PD-04).
    pub(crate) async fn pub_visible(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(PublicationVue, Option<HashSet<Uuid>>), EntDbError> {
        let limite = self.limite_publieur(etab, user, role).await?;
        let v = self.pub_vue(etab, id).await?;
        if matches!(v.statut.as_str(), "brouillon" | "renvoyee") && v.auteur_user_id != user {
            return Err(introuvable());
        }
        if limite.is_some() && v.auteur_user_id != user {
            return Err(introuvable());
        }
        Ok((v, limite))
    }

    // ───────────────────────────── Publications ─────────────────────────────

    pub async fn pub_creer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        cmd: CreerPublication,
    ) -> Result<PublicationVue, EntDbError> {
        let limite = self.limite_publieur(etab, user, role).await?;
        let cmd = CreerPublication {
            etablissement_id: etab,
            auteur_user_id: user,
            ..cmd
        };
        let plan = plan_creer_publication(cmd).map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        verifier_criteres(&mut tx, etab, &plan.criteres, &limite).await?;
        let rubrique: Option<Uuid> = match &plan.rubrique_code {
            None => None,
            Some(code) => {
                let r: Option<(Uuid,)> = sqlx::query_as(
                    "SELECT id FROM ent_pub_rubrique WHERE etablissement_id = $1 AND code = $2 AND actif",
                )
                .bind(etab)
                .bind(code)
                .fetch_optional(&mut *tx)
                .await?;
                Some(
                    r.ok_or(EntDbError::SaisieInvalide(
                        "rubrique inconnue ou désactivée",
                    ))?
                    .0,
                )
            }
        };
        let annee = annee_courante(&mut tx, etab).await?;
        sqlx::query(
            "INSERT INTO ent_pub_publication
                (id, etablissement_id, nature, rubrique_id, trame_code, auteur_user_id, statut, public_vise, importance,
                 justification_importance, annee_scolaire_id)
             VALUES ($1,$2,$3,$4,$5,$6,'brouillon',$7,$8,$9,$10)",
        )
        .bind(plan.id)
        .bind(etab)
        .bind(plan.nature.as_str())
        .bind(rubrique)
        .bind(plan.trame_code)
        .bind(user)
        .bind(plan.public_vise.as_str())
        .bind(plan.importance.as_str())
        .bind(&plan.justification_importance)
        .bind(annee)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO ent_pub_version (id, etablissement_id, publication_id, numero, titre, chapeau, corps, empreinte, cree_par_user_id)
             VALUES ($1,$2,$3,1,$4,$5,$6,$7,$8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(plan.id)
        .bind(&plan.titre)
        .bind(&plan.chapeau)
        .bind(&plan.corps)
        .bind(&plan.empreinte)
        .bind(user)
        .execute(&mut *tx)
        .await?;
        ecrire_criteres(&mut tx, etab, plan.id, &plan.criteres).await?;
        journal_pub(&mut tx, etab, plan.id, "creee", user, None).await?;
        tx.commit().await?;
        self.pub_vue(etab, plan.id).await
    }

    pub async fn pub_modifier_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        m: ModifierPublication,
    ) -> Result<PublicationVue, EntDbError> {
        let limite = self.limite_publieur(etab, user, role).await?;
        let (titre, chapeau, corps) =
            plan_contenu(&m.titre, m.chapeau.as_deref(), &m.corps).map_err(refus)?;
        let empreinte = empreinte_version(&titre, chapeau.as_deref(), &corps);
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let b = charger(&mut tx, etab, id, true).await?;
        if b.auteur != user {
            return Err(introuvable());
        }
        exiger_circuit_ordinaire(&mut tx, etab, id, false).await?;
        if !StatutPublication::parse(&b.statut).is_some_and(|s| s.modifiable()) {
            return Err(EntDbError::ConflitDossier(
                "seul un brouillon ou une publication renvoyée se modifie (une publication se retire ou se corrige)",
            ));
        }
        if let Some(criteres) = &m.criteres {
            verifier_criteres(&mut tx, etab, criteres, &limite).await?;
            ecrire_criteres(&mut tx, etab, id, criteres).await?;
        }
        let numero = b.version + 1;
        sqlx::query(
            "INSERT INTO ent_pub_version (id, etablissement_id, publication_id, numero, titre, chapeau, corps, empreinte, cree_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(numero)
        .bind(&titre)
        .bind(&chapeau)
        .bind(&corps)
        .bind(&empreinte)
        .bind(user)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE ent_pub_publication SET version_courante = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(numero)
        .execute(&mut *tx)
        .await?;
        journal_pub(&mut tx, etab, id, "modifiee", user, None).await?;
        tx.commit().await?;
        self.pub_vue(etab, id).await
    }

    pub async fn pub_lire_une_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<PublicationVue, EntDbError> {
        Ok(self.pub_visible(etab, user, role, id).await?.0)
    }

    pub async fn pub_mes_publications_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<PublicationVue>, EntDbError> {
        let limite = self.limite_publieur(etab, user, role).await?;
        let mut conn = TenantTx::begin(self.pool(), etab).await?;
        let lignes: Vec<LignePub> = sqlx::query_as(&format!(
            "{SELECT_PUB} WHERE p.etablissement_id = $1
               AND (p.statut NOT IN ('brouillon', 'renvoyee') OR p.auteur_user_id = $2)
               AND ($3::boolean = false OR p.auteur_user_id = $2)
             ORDER BY p.cree_le DESC LIMIT 200"
        ))
        .bind(etab)
        .bind(user)
        .bind(limite.is_some())
        .fetch_all(&mut *conn)
        .await?;
        let mut out = Vec::with_capacity(lignes.len());
        for l in lignes {
            let c = criteres_de(&mut conn, etab, l.id).await?;
            out.push(vue_de(l, c));
        }
        Ok(out)
    }

    pub(crate) async fn calculer_audience_pub(
        &self,
        etab: Uuid,
        limite: &Option<HashSet<Uuid>>,
        id: Uuid,
        public: PublicVise,
        conn: &mut sqlx::PgConnection,
    ) -> Result<(Audience, Vec<CritereAudience>), EntDbError> {
        let criteres = criteres_de(conn, etab, id).await?;
        verifier_criteres(conn, etab, &criteres, limite).await?;
        domain_eleve::publication::criteres_du_public(&criteres, public).map_err(refus)?;
        let audience = resoudre_audience_pub(conn, etab, &criteres, public, limite).await?;
        Ok((audience, criteres))
    }

    /// Aperçu : rien ne part. Rend les chiffres et l'empreinte que la publication devra reprendre.
    pub async fn pub_apercu_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ApercuPublication, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let b = charger(&mut tx, etab, id, false).await?;
        // Un valideur délégué lit ce qu'on lui soumet, et cela seulement.
        let limite = if b.statut == "soumise"
            && b.auteur != user
            && crate::publications_an2b::delegation_couvre(&mut tx, etab, user, id).await?
        {
            None
        } else {
            self.limite_publieur(etab, user, role).await?
        };
        // L'auteur voit l'aperçu de ce qu'il peut encore publier, programmer ou soumettre ; le valideur (autre personne,
        // portée établissement) voit l'aperçu exact de ce qu'on lui soumet.
        let en_validation = b.statut == "soumise" && b.auteur != user;
        if en_validation {
            if limite.is_some() {
                return Err(introuvable());
            }
        } else if b.auteur != user {
            return Err(introuvable());
        } else if !(matches!(b.statut.as_str(), "brouillon" | "renvoyee" | "validee")
            || (b.statut == "programmee" && b.reconfirmation))
        {
            return Err(EntDbError::ConflitDossier(
                "cette publication n'a plus d'aperçu à confirmer",
            ));
        }
        let (a, criteres) = self
            .calculer_audience_pub(etab, &limite, id, b.public, &mut tx)
            .await?;
        if a.destinataires.is_empty() {
            return Err(EntDbError::SaisieInvalide(
                "aucun destinataire : la publication n'atteindrait personne",
            ));
        }
        let empreinte = empreinte_diffusion(&b.empreinte, &criteres, &a.destinataires);
        journal_pub(&mut tx, etab, id, "apercu", user, None).await?;
        tx.commit().await?;
        let nb_users: BTreeSet<Uuid> = a.destinataires.iter().map(|(u, _)| *u).collect();
        Ok(ApercuPublication {
            publication_id: id,
            nb_eleves: a.eleves.len(),
            nb_destinataires: nb_users.len(),
            nb_eleves_sans_destinataire: a.eleves_sans_destinataire,
            empreinte,
        })
    }

    /// Publication confirmée : l'audience est **recalculée** ; tout écart avec l'aperçu confirmé est refusé.
    pub async fn pub_publier_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        conf: ConfirmationPublication,
    ) -> Result<PublicationVue, EntDbError> {
        let limite = self.limite_publieur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let b = charger(&mut tx, etab, id, true).await?;
        if b.auteur != user {
            return Err(introuvable());
        }
        exiger_circuit_ordinaire(&mut tx, etab, id, true).await?;
        let actuel = match b.statut.as_str() {
            "brouillon" | "validee" => StatutPublication::parse(&b.statut),
            "programmee" if b.reconfirmation => Some(StatutPublication::Programmee),
            "programmee" => {
                return Err(EntDbError::ConflitDossier(
                    "publication programmée : elle partira à l'heure dite (ou annuler la programmation)",
                ))
            }
            "soumise" => return Err(EntDbError::ConflitDossier("publication en attente de validation")),
            "renvoyee" => return Err(EntDbError::ConflitDossier("publication renvoyée : la corriger et la soumettre de nouveau")),
            "publiee" => return Err(EntDbError::ConflitDossier("publication déjà publiée")),
            _ => return Err(EntDbError::ConflitDossier("la publication n'est plus publiable")),
        };
        if !actuel.is_some_and(|s| s.peut_passer_a(StatutPublication::Publiee)) {
            return Err(EntDbError::ConflitDossier("transition interdite"));
        }
        let (a, criteres) = self
            .calculer_audience_pub(etab, &limite, id, b.public, &mut tx)
            .await?;
        let nb_users: BTreeSet<Uuid> = a.destinataires.iter().map(|(u, _)| *u).collect();
        let empreinte = empreinte_diffusion(&b.empreinte, &criteres, &a.destinataires);
        if a.destinataires.is_empty() {
            return Err(EntDbError::SaisieInvalide("aucun destinataire"));
        }
        if conf.empreinte != empreinte || conf.nb_destinataires != nb_users.len() {
            return Err(EntDbError::ConflitDossier(
                "les destinataires ou le texte ont changé depuis l'aperçu : refaire l'aperçu",
            ));
        }
        // Quatre yeux (§9.2) : au-delà du seuil ou pour l'établissement entier, seule une publication validée par
        // une autre personne part.
        // Une note aux personnels part sous la seule signature de son auteur (socle 17, §7).
        if b.public != PublicVise::Personnels
            && b.valide_par.is_none()
            && domain_eleve::publication::validation_requise_au_dela(
                &criteres,
                nb_users.len(),
                crate::structure_etab::structure::entier(
                    &mut tx,
                    etab,
                    "publications.seuil_validation",
                )
                .await? as usize,
            )
            && !crate::publications_an2b::dispense(&mut tx, etab, role).await?
        {
            return Err(EntDbError::ConflitDossier(
                "cette publication touche l'établissement entier ou un large public : la soumettre à validation",
            ));
        }
        diffuser(&mut tx, etab, id, b.version, user, &a).await?;
        tx.commit().await?;
        self.pub_vue(etab, id).await
    }

    /// Retrait : motif obligatoire ; ce qui n'est pas encore parti est annulé, les avis non lus disparaissent ;
    /// ce qui a été lu a été lu (dit à l'auteur). Un auteur limité ne retire que les siennes.
    pub async fn pub_retirer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        motif: &str,
    ) -> Result<PublicationVue, EntDbError> {
        self.pub_retirer_selon_for_actor(etab, user, role, id, motif, false)
            .await
    }

    /// Comme le retrait ; `erreur_audience` : l'avis ne va qu'à l'auteur et à la direction (R-PB14).
    pub async fn pub_retirer_selon_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        motif: &str,
        erreur_audience: bool,
    ) -> Result<PublicationVue, EntDbError> {
        let limite = self.limite_publieur(etab, user, role).await?;
        let motif = domain_eleve::publication::assainir_texte(motif, false).map_err(refus)?;
        if motif.is_empty() || motif.chars().count() > MOTIF_MAX {
            return Err(EntDbError::SaisieInvalide(
                "motif du retrait : 1 à 300 caractères",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let b = charger(&mut tx, etab, id, true).await?;
        if limite.is_some() && b.auteur != user {
            return Err(introuvable());
        }
        if matches!(b.statut.as_str(), "brouillon" | "renvoyee") && b.auteur != user {
            return Err(introuvable());
        }
        // Représentants : pas de retrait par la direction, seulement une suspension pour une limite légale (AN8).
        let (nature,): (String,) = sqlx::query_as(
            "SELECT nature FROM ent_pub_publication WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if nature == "representants" && b.auteur != user {
            return Err(EntDbError::ConflitDossier(
                "une publication de représentants se suspend pour un motif légal",
            ));
        }
        let cible = StatutPublication::Retiree;
        let actuel = StatutPublication::parse(&b.statut)
            .ok_or(EntDbError::ConflitDossier("état inconnu"))?;
        if !actuel.peut_passer_a(cible) {
            return Err(EntDbError::ConflitDossier(
                "la publication est déjà retirée ou n'est plus retirable",
            ));
        }
        sqlx::query(
            "UPDATE ent_pub_publication
                SET statut = 'retiree', retiree_le = now(), retiree_par_user_id = $3, retrait_motif = $4, modifie_le = now(),
                reconfirmation_requise = false
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(user)
        .bind(&motif)
        .execute(&mut *tx)
        .await?;
        // Lu avant d'annuler : qui a réellement été prévenu.
        let prevenus = crate::publications_an2b::deja_prevenus(&mut tx, etab, id).await?;
        sqlx::query(
            "DELETE FROM ent_notification
              WHERE etablissement_id = $1 AND lu_le IS NULL
                AND id IN (SELECT notification_id FROM ent_notification_envoi
                            WHERE etablissement_id = $1 AND source_type = 'systeme' AND source_id = $2
                              AND notification_id IS NOT NULL)",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE ent_notification_envoi SET statut = 'annule', traite_le = now()
              WHERE etablissement_id = $1 AND source_type = 'systeme' AND source_id = $2 AND statut = 'en_attente'",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        journal_pub(&mut tx, etab, id, "retiree", user, Some(&motif)).await?;
        // AN1c : une publication reprise d'une ancienne annonce la retire aussi (lecture et avis en attente).
        crate::publications_jour::retirer_annonce_reprise(&mut tx, etab, id, user, &motif).await?;
        if actuel == StatutPublication::Publiee {
            let evt = crate::accords_service::publier_evt(
                &mut tx,
                etab,
                types_pub::PUBLICATION_RETIREE,
                id,
                None,
                user,
                serde_json::json!({ "publication_id": id }),
            )
            .await?;
            crate::publications_an2b::avis_de_retrait(
                &mut tx,
                etab,
                id,
                evt,
                user,
                b.auteur,
                erreur_audience,
                prevenus,
            )
            .await?;
        }
        tx.commit().await?;
        self.pub_vue(etab, id).await
    }

    // ───────────────────────────── Côté destinataire ─────────────────────────────

    /// Fil du destinataire : ce qui lui a été adressé et reste publié, l'important d'abord.
    pub async fn pub_fil_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<PublicationFil>, EntDbError> {
        let mut conn = TenantTx::begin(self.pool(), etab).await?;
        let rows: Vec<LigneFil> = sqlx::query_as(&format!(
            "SELECT p.id, p.nature, p.statut, p.version_courante, p.importance, v.titre, v.chapeau, v.corps, p.publiee_le,
                    d.eleve_id,
                    COALESCE(p.epinglee_jusqu_au >= ent_aujourdhui_etab(p.etablissement_id), false) AS epinglee,
                    {LU_A_JOUR} AS lue,
                    p.prise_connaissance_requise AS prise_requise,
                    {PRISE_A_JOUR} AS prise_faite,
                    p.prise_connaissance_echeance AS prise_echeance,
                    (p.nature = 'note_service' AND EXISTS (
                        SELECT 1 FROM ent_personne pe
                          JOIN ent_agent ag ON ag.etablissement_id = pe.etablissement_id AND ag.personne_id = pe.id
                          JOIN ent_absp_absence ab ON ab.etablissement_id = ag.etablissement_id AND ab.agent_id = ag.id
                         WHERE pe.etablissement_id = d.etablissement_id AND pe.user_id = d.user_id
                           AND ab.etat NOT IN ('signalee', 'annulee', 'refusee')
                           AND ab.debut <= p.publiee_le AND ab.fin > p.publiee_le)) AS pendant_absence
               FROM ent_pub_destinataire d
               JOIN ent_pub_publication p ON p.etablissement_id = d.etablissement_id AND p.id = d.publication_id
                                         AND p.statut = 'publiee'
                                         AND NOT ent_pub_est_suspendue(p.etablissement_id, p.id)
               JOIN ent_pub_version v ON v.etablissement_id = p.etablissement_id AND v.publication_id = p.id
                                     AND v.numero = p.version_courante
               LEFT JOIN ent_pub_lecture l ON l.etablissement_id = p.etablissement_id AND l.publication_id = p.id
                                          AND l.user_id = d.user_id
              WHERE d.etablissement_id = $1 AND d.user_id = $2 AND d.retire_le IS NULL AND {CONDITION_LIEN}
              ORDER BY COALESCE(p.epinglee_jusqu_au >= ent_aujourdhui_etab(p.etablissement_id), false) DESC,
                       (p.importance = 'importante') DESC, p.publiee_le DESC, p.id
              LIMIT 300"
        ))
        .bind(etab)
        .bind(user)
        .bind(role)
        .fetch_all(&mut *conn)
        .await?;
        let mut vus = HashSet::new();
        Ok(rows
            .into_iter()
            .filter(|r| vus.insert(r.id))
            .map(|r| PublicationFil {
                id: r.id,
                nature: r.nature,
                statut: r.statut,
                version: r.version_courante,
                epinglee: r.epinglee,
                importance: r.importance,
                titre: r.titre,
                chapeau: r.chapeau,
                corps: r.corps,
                publiee_le: r.publiee_le,
                eleve_id: r.eleve_id,
                lue: r.lue,
                prise_requise: r.prise_requise,
                prise_faite: r.prise_faite,
                prise_echeance: r.prise_echeance,
                pendant_absence: r.pendant_absence,
            })
            .collect())
    }

    /// Fil « Informations » : les publications, puis pour une famille ou un élève les annonces qui lui sont
    /// déjà adressées (mêmes droits que « À la une », [`PgEnt::list_annonces_famille_for_actor`]).
    /// Une annonce n'a pas de suivi de lecture : elle est rendue « lue ».
    pub async fn pub_fil_complet_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<PublicationFil>, EntDbError> {
        let mut fil = self.pub_fil_for_actor(etab, user, role).await?;
        let eleves: Vec<Uuid> = match ent_auth::Role::parse(role) {
            Some(ent_auth::Role::Parent) => self
                .mes_enfants_for_parent(etab, user, role)
                .await?
                .into_iter()
                .map(|x| x.eleve.id)
                .collect(),
            Some(ent_auth::Role::Eleve) => self
                .eleve_id_for_compte(etab, user)
                .await?
                .into_iter()
                .collect(),
            _ => {
                for a in self.list_annonces_for_actor(etab, user, role, 100).await? {
                    if a.statut == domain_eleve::StatutAnnonce::Publiee {
                        fil.push(fil_d_une_annonce(a));
                    }
                }
                fil.sort_by_key(|p| {
                    (
                        !p.epinglee,
                        p.importance != "importante",
                        std::cmp::Reverse(p.publiee_le),
                    )
                });
                return Ok(fil);
            }
        };
        let mut vus: HashSet<Uuid> = HashSet::new();
        for eleve in eleves {
            for a in self
                .list_annonces_famille_for_actor(etab, user, role, eleve)
                .await?
            {
                if !vus.insert(a.id) {
                    continue;
                }
                fil.push(fil_d_une_annonce(a));
            }
        }
        fil.sort_by_key(|p| {
            (
                !p.epinglee,
                p.importance != "importante",
                std::cmp::Reverse(p.publiee_le),
            )
        });
        Ok(fil)
    }

    /// Marque la publication lue (un jour, pas une heure) ; refusée si elle n'est pas adressée à ce compte.
    pub async fn pub_marquer_lue_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let ok: Option<(i32,)> = sqlx::query_as(&format!(
            "SELECT p.version_courante
               FROM ent_pub_destinataire d
               JOIN ent_pub_publication p ON p.etablissement_id = d.etablissement_id AND p.id = d.publication_id
                                         AND p.statut = 'publiee'
                                         AND NOT ent_pub_est_suspendue(p.etablissement_id, p.id)
              WHERE d.etablissement_id = $1 AND d.user_id = $2 AND d.publication_id = $4 AND d.retire_le IS NULL
                AND {CONDITION_LIEN}
              LIMIT 1"
        ))
        .bind(etab)
        .bind(user)
        .bind(role)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        let (version,) = ok.ok_or_else(introuvable)?;
        sqlx::query(
            "INSERT INTO ent_pub_lecture (etablissement_id, publication_id, user_id, lu_le, version_numero)
             VALUES ($1,$2,$3, ent_aujourdhui_etab($1), $4)
             ON CONFLICT (etablissement_id, publication_id, user_id)
             DO UPDATE SET lu_le = EXCLUDED.lu_le, version_numero = EXCLUDED.version_numero
              WHERE COALESCE(ent_pub_lecture.version_numero, 1) < EXCLUDED.version_numero",
        )
        .bind(etab)
        .bind(id)
        .bind(user)
        .bind(version)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

/// Une annonce de l'ancien module, telle qu'elle paraît dans la liste unique (sans suivi de lecture : « lue »).
fn fil_d_une_annonce(a: domain_eleve::Annonce) -> PublicationFil {
    PublicationFil {
        id: a.id,
        nature: "annonce".into(),
        statut: "publiee".into(),
        version: 1,
        epinglee: false,
        importance: "normale".into(),
        titre: a.titre,
        chapeau: None,
        corps: a.corps,
        publiee_le: Some(a.created_at),
        eleve_id: None,
        lue: true,
        prise_requise: false,
        prise_faite: false,
        prise_echeance: None,
        pendant_absence: false,
    }
}

impl PgEnt {
    /// Droit de publier et portée de l'auteur : `None` = tout l'établissement, `Some(élèves)` = périmètre limité.
    pub(crate) async fn limite_publieur(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Option<HashSet<Uuid>>, EntDbError> {
        self.exiger_action_quelconque(etab, user, role, Action::AnnoncesPublier)
            .await?;
        self.eleves_autorises(etab, user, role, Action::AnnoncesPublier)
            .await
    }

    pub async fn pub_rubriques_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<RubriqueVue>, EntDbError> {
        self.limite_publieur(etab, user, role).await?;
        let rows: Vec<(Uuid, String, String, i16, bool)> = sqlx::query_as(
            "SELECT id, code, libelle, ordre, actif FROM ent_pub_rubrique
              WHERE etablissement_id = $1 ORDER BY ordre, libelle",
        )
        .bind(etab)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, code, libelle, ordre, actif)| RubriqueVue {
                id,
                code,
                libelle,
                ordre,
                actif,
            })
            .collect())
    }

    /// Crée une rubrique (liste courte, D-023) : réservé à qui publie pour tout l'établissement.
    pub async fn pub_rubrique_creer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        code: &str,
        libelle: &str,
        ordre: i16,
    ) -> Result<RubriqueVue, EntDbError> {
        if self.limite_publieur(etab, user, role).await?.is_some() {
            return Err(EntDbError::Forbidden);
        }
        let code = code.trim().to_ascii_lowercase();
        let libelle = domain_eleve::publication::assainir_texte(libelle, false).map_err(refus)?;
        if libelle.is_empty() || libelle.chars().count() > 80 {
            return Err(EntDbError::SaisieInvalide(
                "libellé de rubrique : 1 à 80 caractères",
            ));
        }
        if code.len() < 2
            || code.len() > 40
            || !code.starts_with(|c: char| c.is_ascii_lowercase())
            || !code
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        {
            return Err(EntDbError::SaisieInvalide(
                "code de rubrique : minuscules, chiffres et _ (2 à 40)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (nb,): (i64,) =
            sqlx::query_as("SELECT count(*) FROM ent_pub_rubrique WHERE etablissement_id = $1")
                .bind(etab)
                .fetch_one(&mut *tx)
                .await?;
        if nb >= 20 {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "liste de rubriques déjà longue (20 au plus)",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_pub_rubrique (id, etablissement_id, code, libelle, ordre)
             VALUES ($1,$2,$3,$4,$5) ON CONFLICT (etablissement_id, code) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(&code)
        .bind(&libelle)
        .bind(ordre)
        .execute(&mut *tx)
        .await?;
        let (id, libelle, ordre, actif): (Uuid, String, i16, bool) = sqlx::query_as(
            "SELECT id, libelle, ordre, actif FROM ent_pub_rubrique WHERE etablissement_id = $1 AND code = $2",
        )
        .bind(etab)
        .bind(&code)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(RubriqueVue {
            id,
            code,
            libelle,
            ordre,
            actif,
        })
    }
}
