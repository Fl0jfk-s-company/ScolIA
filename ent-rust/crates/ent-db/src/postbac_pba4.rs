//! Socle 51, lot PBA4 : **CPGE**. Convention avec l'université, inscription parallèle de chaque étudiant (alerte de fin décembre),
//! trinômes de colle, colloscope proposé (algorithme de rotation ou saisie) puis **publié par un humain**, colles du jour du
//! colleur, notes de colle avec historique, report ou remplacement d'un colleur absent, heures de colle par mois et crédits
//! annuels attribués par une instance. Conception : `docs/socles/51_POST_BAC_APPRENTISSAGE.md` §10, §20.3 (PBA-130 à 141).
//!
//! * Droits : `postbac.cpge` (coordination, aucun rôle par défaut) et `cpge.colles` (colleur : **ses** colles seulement).
//! * Un colleur n'est jamais en deux lieux, un trinôme n'a jamais deux colles en même temps, un étudiant n'est jamais dans deux
//!   trinômes en même temps : contraintes d'exclusion en base, doublées ici pour un message clair.
//! * Aucun calcul ne dépend de l'horloge de la machine : les dates de contrôle sont des paramètres (règle 33).
//! * Hors lot : transmission de la liste à l'université (échange du socle 9), attestation descriptive (socle 7). La note de colle alimente
//!   une évaluation du socle 21 (R-PBA29) : voir `postbac_pba4_eval`.

use crate::internat_nuit::{conflit, db, refus};
use crate::personnels::agent_du_user_tx;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use uuid::Uuid;

pub const ETATS_COLLOSCOPE: [&str; 3] = ["propose", "publie", "remplace"];
pub const ETATS_COLLE: [&str; 5] = ["proposee", "prevue", "faite", "reportee", "annulee"];

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn erreur_ecriture(e: sqlx::Error) -> EntDbError {
    match &e {
        sqlx::Error::Database(d) => match d.code().as_deref() {
            Some("23P01") => conflit("chevauchement : colleur, trinôme, étudiant ou convention déjà pris sur cette période"),
            Some("23505") => conflit("cet enregistrement existe déjà"),
            Some("23503") => introuvable(),
            Some("23514") => refus("valeur refusée (format, dates ou nature d'unité)"),
            _ => db(e),
        },
        _ => db(e),
    }
}

fn vide_en_none(s: &Option<String>) -> Option<String> {
    s.as_ref()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

#[derive(Debug, Clone)]
pub struct NouvelleConvention {
    pub unite_id: Uuid,
    pub universite_libelle: String,
    pub universite_uai: Option<String>,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub objet_id: Option<Uuid>,
}

#[derive(Debug, Clone)]
pub struct DeclarationInscription {
    pub eleve_id: Uuid,
    pub annee_id: Uuid,
    pub convention_id: Uuid,
    /// Date de l'inscription à l'université quand elle est confirmée ; vide : déclarée seulement.
    pub inscrit_le: Option<NaiveDate>,
    pub numero_etudiant: Option<String>,
    pub attestation_cvec_objet_id: Option<Uuid>,
}

/// Étudiant d'une CPGE sans inscription parallèle confirmée alors que la date limite est passée (CPB-21, R-PBA23).
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct EtudiantNonInscrit {
    pub eleve_id: Uuid,
    /// Une inscription est déclarée mais sans date de confirmation.
    pub declaree: bool,
}

#[derive(Debug, Clone)]
pub struct NouvelleColle {
    pub trinome_id: Uuid,
    pub matiere_id: Uuid,
    pub colleur_agent_id: Uuid,
    pub creneau_debut: DateTime<Utc>,
    pub duree_minutes: i32,
    pub salle_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Colloscope {
    pub id: Uuid,
    pub unite_id: Uuid,
    pub annee_id: Uuid,
    pub version: i32,
    pub etat: String,
    pub origine: String,
}

/// Une colle vue par son colleur ou la coordination.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct ColleVue {
    pub id: Uuid,
    pub colloscope_id: Uuid,
    pub trinome_id: Uuid,
    pub matiere_id: Uuid,
    pub colleur_agent_id: Uuid,
    pub creneau_debut: DateTime<Utc>,
    pub duree_minutes: i32,
    pub salle_id: Option<Uuid>,
    pub etat: String,
}

/// Une colle du jour, avec le nom de la matière (lecture du colleur : l'écran ne montre pas des identifiants).
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct ColleJourVue {
    pub id: Uuid,
    pub colloscope_id: Uuid,
    pub trinome_id: Uuid,
    pub matiere_id: Uuid,
    pub matiere_libelle: Option<String>,
    pub colleur_agent_id: Uuid,
    pub creneau_debut: DateTime<Utc>,
    pub duree_minutes: i32,
    pub salle_id: Option<Uuid>,
    pub etat: String,
}

#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct NoteColle {
    pub eleve_id: Uuid,
    pub version: i32,
    pub absent: bool,
    pub note: Option<f64>,
    pub appreciation: Option<String>,
}

/// Une colle du colloscope **publié**, vue par l'étudiant du trinôme (`GET /postbac/cpge/mon-colloscope`) : son colleur, son créneau,
/// et **sa** note courante (jamais celle des autres membres du trinôme).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct MaColle {
    pub id: Uuid,
    pub trinome_numero: i16,
    pub matiere_libelle: Option<String>,
    pub colleur_libelle: Option<String>,
    pub creneau_debut: DateTime<Utc>,
    pub duree_minutes: i32,
    pub salle_libelle: Option<String>,
    pub etat: String,
    pub motif_report: Option<String>,
    pub absent: Option<bool>,
    pub note: Option<f64>,
    pub appreciation: Option<String>,
}

/// Le colloscope d'un étudiant : ses colles, ses camarades de trinôme (nom et prénom) et ses crédits de l'année.
#[derive(Debug, Clone, PartialEq)]
pub struct MonColloscope {
    pub colles: Vec<MaColle>,
    pub camarades: Vec<String>,
    pub credits: Option<i16>,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct ConventionVue {
    pub id: Uuid,
    pub universite_libelle: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

/// Un membre actif d'un trinôme (une ligne par membre).
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct MembreTrinome {
    pub trinome_id: Uuid,
    pub numero: i16,
    pub eleve_id: Uuid,
    pub libelle: String,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct HeuresColleur {
    pub colleur_agent_id: Uuid,
    pub minutes: i64,
    pub colles: i64,
}

/// Une offre de colle récurrente : un colleur, une matière, un créneau de référence (la première semaine).
#[derive(Debug, Clone)]
pub struct OffreColle {
    pub matiere_id: Uuid,
    pub colleur_agent_id: Uuid,
    pub creneau_debut: DateTime<Utc>,
    pub duree_minutes: i32,
    pub salle_id: Option<Uuid>,
}

/// Rotation hebdomadaire simple (PBA-135, proposition seulement) : à la semaine `s`, l'offre `k` reçoit le trinôme
/// `(s + k) mod n`. Tant qu'il n'y a pas plus d'offres que de trinômes, aucun trinôme n'a deux colles la même semaine.
/// Retourne `None` si les entrées ne permettent pas une rotation (aucun trinôme, aucune offre, plus d'offres que de trinômes).
pub fn proposer_rotation(
    trinomes: &[Uuid],
    offres: &[OffreColle],
    semaines: usize,
) -> Option<Vec<NouvelleColle>> {
    if trinomes.is_empty() || offres.is_empty() || offres.len() > trinomes.len() || semaines == 0 {
        return None;
    }
    let n = trinomes.len();
    let mut colles = Vec::with_capacity(semaines * offres.len());
    for s in 0..semaines {
        for (k, o) in offres.iter().enumerate() {
            colles.push(NouvelleColle {
                trinome_id: trinomes[(s + k) % n],
                matiere_id: o.matiere_id,
                colleur_agent_id: o.colleur_agent_id,
                creneau_debut: o.creneau_debut + Duration::weeks(s as i64),
                duree_minutes: o.duree_minutes,
                salle_id: o.salle_id,
            });
        }
    }
    Some(colles)
}

/// Deux colles se chevauchent-elles (même colleur ou même trinôme) dans une proposition ? Contrôle avant écriture.
fn chevauchements(colles: &[NouvelleColle]) -> bool {
    for (i, a) in colles.iter().enumerate() {
        let fin_a = a.creneau_debut + Duration::minutes(i64::from(a.duree_minutes));
        for b in &colles[i + 1..] {
            let fin_b = b.creneau_debut + Duration::minutes(i64::from(b.duree_minutes));
            let recouvre = a.creneau_debut < fin_b && b.creneau_debut < fin_a;
            if recouvre
                && (a.colleur_agent_id == b.colleur_agent_id || a.trinome_id == b.trinome_id)
            {
                return true;
            }
        }
    }
    false
}

/// Date limite d'inscription parallèle d'une année : le 31 décembre de l'année de rentrée (R-PBA23).
pub fn date_limite_inscription(debut_annee: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(debut_annee.year(), 12, 31).unwrap_or(debut_annee)
}

impl PgEnt {
    pub(crate) async fn cpge_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::PostbacCpge)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// PBA-130 : enregistre la convention avec l'université (deux conventions d'une unité ne se chevauchent pas).
    pub async fn cpge_convention_enregistrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: &NouvelleConvention,
    ) -> Result<Uuid, EntDbError> {
        self.cpge_exiger(etab, acteur, role).await?;
        let libelle = n.universite_libelle.trim().to_string();
        if libelle.is_empty() {
            return Err(refus("université : libellé obligatoire"));
        }
        let uai = vide_en_none(&n.universite_uai).map(|u| u.to_uppercase());
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_cpge_convention_universite (id, etablissement_id, unite_id, universite_libelle, universite_uai, du, au, objet_id, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(n.unite_id)
        .bind(&libelle)
        .bind(uai)
        .bind(n.du)
        .bind(n.au)
        .bind(n.objet_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Conventions d'une unité CPGE (la plus récente d'abord).
    pub async fn cpge_conventions(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        unite: Uuid,
    ) -> Result<Vec<ConventionVue>, EntDbError> {
        self.cpge_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as::<_, ConventionVue>(
            "SELECT id, universite_libelle, du, au FROM ent_cpge_convention_universite WHERE etablissement_id = $1 AND unite_id = $2 ORDER BY du DESC",
        )
        .bind(etab)
        .bind(unite)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// PBA-131 : déclare (ou complète) l'inscription parallèle d'un étudiant pour une année. Une seule par étudiant et par année :
    /// une seconde déclaration confirme l'inscription, ajoute l'attestation CVEC ou le numéro, et laisse une ligne au journal.
    pub async fn cpge_inscription_declarer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        d: &DeclarationInscription,
    ) -> Result<Uuid, EntDbError> {
        self.cpge_exiger(etab, acteur, role).await?;
        let numero = vide_en_none(&d.numero_etudiant);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ex: Option<(Uuid, Option<NaiveDate>, Option<String>, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, inscrit_le, numero_etudiant, attestation_cvec_objet_id FROM ent_cpge_inscription_parallele \
             WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(d.eleve_id)
        .bind(d.annee_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (id, actions): (Uuid, Vec<&str>) = if let Some((id, inscrit, num, att)) = ex {
            let mut a = Vec::new();
            if d.inscrit_le.is_some() && inscrit.is_none() {
                a.push("confirmee");
            }
            if d.attestation_cvec_objet_id.is_some() && att.is_none() {
                a.push("attestation");
            }
            if numero.is_some() && numero != num {
                a.push("numero");
            }
            sqlx::query(
                "UPDATE ent_cpge_inscription_parallele SET inscrit_le = COALESCE(inscrit_le, $3), \
                 numero_etudiant = COALESCE($4, numero_etudiant), attestation_cvec_objet_id = COALESCE(attestation_cvec_objet_id, $5) \
                 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(d.inscrit_le)
            .bind(&numero)
            .bind(d.attestation_cvec_objet_id)
            .execute(&mut *tx)
            .await
            .map_err(erreur_ecriture)?;
            (id, a)
        } else {
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_cpge_inscription_parallele (id, etablissement_id, eleve_id, annee_id, convention_id, inscrit_le, \
                 numero_etudiant, attestation_cvec_objet_id, declare_par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
            )
            .bind(id)
            .bind(etab)
            .bind(d.eleve_id)
            .bind(d.annee_id)
            .bind(d.convention_id)
            .bind(d.inscrit_le)
            .bind(&numero)
            .bind(d.attestation_cvec_objet_id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(erreur_ecriture)?;
            (id, vec!["declaree"])
        };
        for a in actions {
            sqlx::query(
                "INSERT INTO ent_cpge_inscription_journal (id, etablissement_id, inscription_id, acteur_user_id, action) VALUES ($1,$2,$3,$4,$5)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(acteur)
            .bind(a)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// PBA-132 : étudiants de la CPGE sans inscription parallèle confirmée, une fois la date limite (31 décembre) dépassée.
    /// `jour` est la date de contrôle fournie par l'appelant ; avant la limite, la liste est vide.
    pub async fn cpge_non_inscrits(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        unite: Uuid,
        annee: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<EtudiantNonInscrit>, EntDbError> {
        self.cpge_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let debut: Option<(NaiveDate,)> = sqlx::query_as(
            "SELECT date_debut FROM ent_annee_scolaire WHERE id = $1 AND etablissement_id = $2",
        )
        .bind(annee)
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((debut,)) = debut else {
            return Err(introuvable());
        };
        if jour <= date_limite_inscription(debut) {
            tx.commit().await.map_err(db)?;
            return Ok(Vec::new());
        }
        let v = sqlx::query_as::<_, EtudiantNonInscrit>(
            "SELECT e.eleve_id, (i.id IS NOT NULL) AS declaree FROM ( \
                 SELECT DISTINCT a.eleve_id FROM ent_affectation a \
                 JOIN ent_postbac_sous_public sp ON sp.etablissement_id = a.etablissement_id AND sp.groupe_id = a.groupe_id \
                 WHERE a.etablissement_id = $1 AND sp.unite_id = $2 AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3) \
             ) e LEFT JOIN ent_cpge_inscription_parallele i ON i.etablissement_id = $1 AND i.eleve_id = e.eleve_id AND i.annee_id = $4 \
             WHERE i.inscrit_le IS NULL ORDER BY e.eleve_id",
        )
        .bind(etab)
        .bind(unite)
        .bind(jour)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// PBA-134 : constitue un trinôme (deux ou trois étudiants) à partir d'une date. Un étudiant n'est jamais dans deux trinômes.
    pub async fn cpge_trinome_creer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        unite: Uuid,
        annee: Uuid,
        numero: i16,
        membres: &[Uuid],
        du: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        self.cpge_exiger(etab, acteur, role).await?;
        if !(2..=3).contains(&membres.len()) {
            return Err(refus("un trinôme réunit deux ou trois étudiants"));
        }
        let mut distincts = membres.to_vec();
        distincts.sort();
        distincts.dedup();
        if distincts.len() != membres.len() {
            return Err(refus("un étudiant ne figure qu'une fois dans un trinôme"));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_cpge_trinome (id, etablissement_id, unite_id, annee_id, numero, cree_par_user_id) VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(etab)
        .bind(unite)
        .bind(annee)
        .bind(numero)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        for m in membres {
            sqlx::query("INSERT INTO ent_cpge_trinome_membre (id, etablissement_id, trinome_id, eleve_id, du) VALUES ($1,$2,$3,$4,$5)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(m)
                .bind(du)
                .execute(&mut *tx)
                .await
                .map_err(erreur_ecriture)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// PBA-135 : enregistre une **proposition** de colloscope (version suivante). Rien n'est visible des étudiants avant la
    /// publication (PBA-136). Les chevauchements d'une même proposition sont refusés.
    pub async fn cpge_colloscope_proposer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        unite: Uuid,
        annee: Uuid,
        periode: (NaiveDate, NaiveDate),
        origine: &str,
        colles: &[NouvelleColle],
    ) -> Result<Uuid, EntDbError> {
        self.cpge_exiger(etab, acteur, role).await?;
        if !["algorithme", "saisie"].contains(&origine) {
            return Err(refus("origine du colloscope : algorithme ou saisie"));
        }
        if colles.is_empty() {
            return Err(refus("un colloscope contient au moins une colle"));
        }
        if chevauchements(colles) {
            return Err(conflit(
                "la proposition place un colleur ou un trinôme en deux endroits à la fois",
            ));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (version,): (i32,) = sqlx::query_as(
            "SELECT COALESCE(max(version), 0) + 1 FROM ent_cpge_colloscope WHERE etablissement_id = $1 AND unite_id = $2 AND annee_id = $3",
        )
        .bind(etab)
        .bind(unite)
        .bind(annee)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_cpge_colloscope (id, etablissement_id, unite_id, annee_id, version, periode_du, periode_au, origine, propose_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(unite)
        .bind(annee)
        .bind(version)
        .bind(periode.0)
        .bind(periode.1)
        .bind(origine)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        for c in colles {
            sqlx::query(
                "INSERT INTO ent_cpge_colle (id, etablissement_id, colloscope_id, trinome_id, matiere_id, colleur_agent_id, creneau_debut, duree_minutes, creneau_fin, salle_id) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$7 + make_interval(mins => $8),$9)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(c.trinome_id)
            .bind(c.matiere_id)
            .bind(c.colleur_agent_id)
            .bind(c.creneau_debut)
            .bind(c.duree_minutes)
            .bind(c.salle_id)
            .execute(&mut *tx)
            .await
            .map_err(erreur_ecriture)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// PBA-136 : publie une proposition. La version publiée précédente devient « remplacée » et ses colles à venir (non faites)
    /// sont annulées ; les colles proposées deviennent prévues. Un conflit de créneau avec une colle déjà faite refuse la publication.
    pub async fn cpge_colloscope_publier(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        colloscope: Uuid,
    ) -> Result<(), EntDbError> {
        self.cpge_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c: Option<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT unite_id, annee_id, etat FROM ent_cpge_colloscope WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(colloscope)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((unite, annee, etat)) = c else {
            return Err(introuvable());
        };
        if etat != "propose" {
            return Err(conflit("seule une proposition se publie"));
        }
        let ancien: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_cpge_colloscope WHERE etablissement_id = $1 AND unite_id = $2 AND annee_id = $3 AND etat = 'publie' FOR UPDATE",
        )
        .bind(etab)
        .bind(unite)
        .bind(annee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some((ancien,)) = ancien {
            sqlx::query("UPDATE ent_cpge_colle SET etat = 'annulee' WHERE etablissement_id = $1 AND colloscope_id = $2 AND etat = 'prevue'")
                .bind(etab)
                .bind(ancien)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            sqlx::query("UPDATE ent_cpge_colloscope SET etat = 'remplace' WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(ancien)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        sqlx::query("UPDATE ent_cpge_colle SET etat = 'prevue' WHERE etablissement_id = $1 AND colloscope_id = $2 AND etat = 'proposee'")
            .bind(etab)
            .bind(colloscope)
            .execute(&mut *tx)
            .await
            .map_err(erreur_ecriture)?;
        sqlx::query(
            "UPDATE ent_cpge_colloscope SET etat = 'publie', publie_le = now(), publie_par_user_id = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(colloscope)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        // Étudiants et colleurs concernés prévenus (ENT, e-mail, push), dans la même transaction.
        crate::notif_modules::colloscope_publie(&mut tx, etab, colloscope).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Trinômes d'une unité pour une année, avec leurs membres à la date donnée (coordination).
    pub async fn cpge_trinomes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        unite: Uuid,
        annee: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<MembreTrinome>, EntDbError> {
        self.cpge_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as::<_, MembreTrinome>(
            "SELECT t.id AS trinome_id, t.numero, e.id AS eleve_id, btrim(e.nom || ' ' || COALESCE(e.prenom, '')) AS libelle \
             FROM ent_cpge_trinome t \
             LEFT JOIN ent_cpge_trinome_membre m ON m.etablissement_id = t.etablissement_id AND m.trinome_id = t.id \
                  AND m.du <= $4 AND (m.au IS NULL OR m.au > $4) \
             LEFT JOIN ent_eleve e ON e.id = m.eleve_id AND e.etablissement_id = m.etablissement_id \
             WHERE t.etablissement_id = $1 AND t.unite_id = $2 AND t.annee_id = $3 AND e.id IS NOT NULL \
             ORDER BY t.numero, 4",
        )
        .bind(etab)
        .bind(unite)
        .bind(annee)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Colloscopes d'une unité et d'une année (coordination).
    pub async fn cpge_colloscopes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        unite: Uuid,
        annee: Uuid,
    ) -> Result<Vec<Colloscope>, EntDbError> {
        self.cpge_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as::<_, Colloscope>(
            "SELECT id, unite_id, annee_id, version, etat, origine FROM ent_cpge_colloscope \
             WHERE etablissement_id = $1 AND unite_id = $2 AND annee_id = $3 ORDER BY version",
        )
        .bind(etab)
        .bind(unite)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Identifie l'agent colleur de l'acteur ; la coordination (`postbac.cpge`) n'en a pas besoin.
    async fn colleur_ou_coordination(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(bool, Option<Uuid>), EntDbError> {
        let coord = self
            .a_action_etablissement(etab, acteur, role, Action::PostbacCpge)
            .await?;
        let colleur = self
            .a_action_etablissement(etab, acteur, role, Action::PostbacColles)
            .await?;
        if !coord && !colleur {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let agent = agent_du_user_tx(&mut tx, etab, acteur).await?;
        tx.commit().await.map_err(db)?;
        if !coord && agent.is_none() {
            return Err(EntDbError::Forbidden);
        }
        Ok((coord, agent))
    }

    /// PBA-137 : colles prévues ou faites d'un jour (fuseau de Paris). Un colleur ne voit que les siennes ; la coordination, toutes.
    pub async fn cpge_colles_du_jour(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<Vec<ColleJourVue>, EntDbError> {
        let (coord, agent) = self.colleur_ou_coordination(etab, acteur, role).await?;
        let filtre = if coord { None } else { agent };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as::<_, ColleJourVue>(
            "SELECT c.id, c.colloscope_id, c.trinome_id, c.matiere_id, m.libelle AS matiere_libelle, c.colleur_agent_id, c.creneau_debut, c.duree_minutes, c.salle_id, c.etat \
             FROM ent_cpge_colle c LEFT JOIN ent_matiere m ON m.etablissement_id = c.etablissement_id AND m.id = c.matiere_id \
             WHERE c.etablissement_id = $1 AND c.etat IN ('prevue', 'faite') \
             AND (c.creneau_debut AT TIME ZONE 'Europe/Paris')::date = $2 AND ($3::uuid IS NULL OR c.colleur_agent_id = $3) \
             ORDER BY c.creneau_debut",
        )
        .bind(etab)
        .bind(jour)
        .bind(filtre)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Charge une colle et vérifie que l'acteur en est le colleur (ou la coordination).
    async fn colle_a_gerer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        colle: Uuid,
    ) -> Result<ColleVue, EntDbError> {
        let (coord, agent) = self.colleur_ou_coordination(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = sqlx::query_as::<_, ColleVue>(
            "SELECT id, colloscope_id, trinome_id, matiere_id, colleur_agent_id, creneau_debut, duree_minutes, salle_id, etat \
             FROM ent_cpge_colle WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(colle)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        if !coord && agent != Some(c.colleur_agent_id) {
            // Un colleur ne touche jamais la colle d'un autre ; il apprend seulement qu'elle n'est pas à lui.
            return Err(EntDbError::Forbidden);
        }
        Ok(c)
    }

    /// PBA-138 : saisit la note et l'appréciation d'un étudiant du trinôme. Chaque saisie ajoute une version (CPB-27) ; la colle
    /// passe à « faite » et ses heures sont comptées une seule fois (PBA-140). Réservé au colleur de la colle ou à la coordination.
    pub async fn cpge_colle_noter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        colle: Uuid,
        eleve: Uuid,
        note: Option<f64>,
        absent: bool,
        appreciation: Option<String>,
    ) -> Result<i32, EntDbError> {
        let c = self.colle_a_gerer(etab, acteur, role, colle).await?;
        if !["prevue", "faite"].contains(&c.etat.as_str()) {
            return Err(conflit("on ne note qu'une colle prévue ou faite"));
        }
        if absent && note.is_some() {
            return Err(refus("un absent n'a pas de note"));
        }
        if note.is_none() && !absent {
            return Err(refus("une note ou une absence est obligatoire"));
        }
        if let Some(n) = note {
            if !(0.0..=20.0).contains(&n) {
                return Err(refus("la note est comprise entre 0 et 20"));
            }
        }
        let appreciation = vide_en_none(&appreciation);
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let membre: Option<(i32,)> = sqlx::query_as(
            "SELECT 1 FROM ent_cpge_trinome_membre WHERE etablissement_id = $1 AND trinome_id = $2 AND eleve_id = $3 \
             AND du <= (SELECT (creneau_debut AT TIME ZONE 'Europe/Paris')::date FROM ent_cpge_colle WHERE etablissement_id = $1 AND id = $4) \
             AND (au IS NULL OR au > (SELECT (creneau_debut AT TIME ZONE 'Europe/Paris')::date FROM ent_cpge_colle WHERE etablissement_id = $1 AND id = $4))",
        )
        .bind(etab)
        .bind(c.trinome_id)
        .bind(eleve)
        .bind(colle)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if membre.is_none() {
            return Err(refus(
                "cet étudiant ne fait pas partie du trinôme de la colle",
            ));
        }
        let (version,): (i32,) = sqlx::query_as(
            "SELECT COALESCE(max(version), 0) + 1 FROM ent_cpge_colle_note WHERE etablissement_id = $1 AND colle_id = $2 AND eleve_id = $3",
        )
        .bind(etab)
        .bind(colle)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_cpge_colle_note (id, etablissement_id, colle_id, eleve_id, version, absent, note, appreciation, saisi_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7::float8::numeric,$8,$9)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(colle)
        .bind(eleve)
        .bind(version)
        .bind(absent)
        .bind(note)
        .bind(appreciation)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        if c.etat == "prevue" {
            sqlx::query(
                "UPDATE ent_cpge_colle SET etat = 'faite' WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(colle)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        sqlx::query(
            "INSERT INTO ent_cpge_colle_heure (id, etablissement_id, colle_id, colleur_agent_id, minutes, mois) \
             SELECT $3, etablissement_id, id, colleur_agent_id, duree_minutes, \
                    date_trunc('month', creneau_debut AT TIME ZONE 'Europe/Paris')::date \
             FROM ent_cpge_colle WHERE etablissement_id = $1 AND id = $2 ON CONFLICT (etablissement_id, colle_id) DO NOTHING",
        )
        .bind(etab)
        .bind(colle)
        .bind(Uuid::new_v4())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // R-PBA29 : la note alimente l'évaluation liée du socle 21, dans la même transaction.
        Self::cpge_colle_reporter_evaluation_tx(
            &mut tx,
            etab,
            acteur,
            jour,
            c.colloscope_id,
            c.matiere_id,
            eleve,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(version)
    }

    /// Notes courantes (dernière version de chaque étudiant) d'une colle : colleur de la colle ou coordination.
    pub async fn cpge_colle_notes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        colle: Uuid,
    ) -> Result<Vec<NoteColle>, EntDbError> {
        self.colle_a_gerer(etab, acteur, role, colle).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as::<_, NoteColle>(
            "SELECT DISTINCT ON (eleve_id) eleve_id, version, absent, note::float8 AS note, appreciation \
             FROM ent_cpge_colle_note WHERE etablissement_id = $1 AND colle_id = $2 ORDER BY eleve_id, version DESC",
        )
        .bind(etab)
        .bind(colle)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Étudiants du trinôme d'une colle, à la date de la colle : le colleur de la colle ou la coordination (nom et prénom seulement).
    pub async fn cpge_colle_membres(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        colle: Uuid,
    ) -> Result<Vec<crate::postbac_ref::Choix>, EntDbError> {
        let c = self.colle_a_gerer(etab, acteur, role, colle).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as::<_, crate::postbac_ref::Choix>(
            "SELECT e.id, btrim(e.nom || ' ' || COALESCE(e.prenom, '')) AS libelle FROM ent_cpge_trinome_membre m \
             JOIN ent_eleve e ON e.id = m.eleve_id AND e.etablissement_id = m.etablissement_id \
             WHERE m.etablissement_id = $1 AND m.trinome_id = $2 \
               AND m.du <= (SELECT (creneau_debut AT TIME ZONE 'Europe/Paris')::date FROM ent_cpge_colle WHERE etablissement_id = $1 AND id = $3) \
               AND (m.au IS NULL OR m.au > (SELECT (creneau_debut AT TIME ZONE 'Europe/Paris')::date FROM ent_cpge_colle WHERE etablissement_id = $1 AND id = $3)) \
             ORDER BY 2",
        )
        .bind(etab)
        .bind(c.trinome_id)
        .bind(colle)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// PBA-139 : reporte une colle (motif obligatoire). Avec un nouveau créneau ou un colleur remplaçant, une nouvelle colle prévue
    /// la remplace ; sinon le trinôme est simplement prévenu par l'état « reportée » (CPB-25).
    pub async fn cpge_colle_reporter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        colle: Uuid,
        motif: &str,
        remplacement: Option<(DateTime<Utc>, Uuid)>,
    ) -> Result<Option<Uuid>, EntDbError> {
        let c = self.colle_a_gerer(etab, acteur, role, colle).await?;
        let motif = motif.trim().to_string();
        if motif.is_empty() {
            return Err(refus("le motif du report est obligatoire"));
        }
        if c.etat != "prevue" {
            return Err(conflit("seule une colle prévue se reporte"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE ent_cpge_colle SET etat = 'reportee', motif_report = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(colle)
            .bind(&motif)
            .execute(&mut *tx)
            .await
            .map_err(erreur_ecriture)?;
        let nouvelle = if let Some((debut, colleur)) = remplacement {
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_cpge_colle (id, etablissement_id, colloscope_id, trinome_id, matiere_id, colleur_agent_id, creneau_debut, duree_minutes, creneau_fin, salle_id, etat, remplace_colle_id) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$7 + make_interval(mins => $8),$9,'prevue',$10)",
            )
            .bind(id)
            .bind(etab)
            .bind(c.colloscope_id)
            .bind(c.trinome_id)
            .bind(c.matiere_id)
            .bind(colleur)
            .bind(debut)
            .bind(c.duree_minutes)
            .bind(c.salle_id)
            .bind(colle)
            .execute(&mut *tx)
            .await
            .map_err(erreur_ecriture)?;
            Some(id)
        } else {
            None
        };
        // Le trinôme est prévenu du report (CPB-25), le colleur remplaçant de sa nouvelle colle.
        crate::notif_modules::colle_reportee(
            &mut tx,
            etab,
            colle,
            c.trinome_id,
            c.creneau_debut,
            nouvelle.zip(remplacement.map(|r| r.1)),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(nouvelle)
    }

    /// PBA-140 : heures de colle d'un mois (premier jour du mois). La coordination voit tous les colleurs ; un colleur, les siennes
    /// seulement (R-PBA45).
    pub async fn cpge_heures_mois(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        mois: NaiveDate,
    ) -> Result<Vec<HeuresColleur>, EntDbError> {
        let (coord, agent) = self.colleur_ou_coordination(etab, acteur, role).await?;
        let filtre = if coord { None } else { agent };
        let mois = mois.with_day(1).unwrap_or(mois);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as::<_, HeuresColleur>(
            "SELECT colleur_agent_id, sum(minutes)::bigint AS minutes, count(*)::bigint AS colles FROM ent_cpge_colle_heure \
             WHERE etablissement_id = $1 AND mois = $2 AND ($3::uuid IS NULL OR colleur_agent_id = $3) \
             GROUP BY colleur_agent_id ORDER BY colleur_agent_id",
        )
        .bind(etab)
        .bind(mois)
        .bind(filtre)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// PBA-141 : attribue les crédits annuels (0 à 60) d'un étudiant, par décision d'une instance nommée. Chaque décision ajoute
    /// une version ; le total d'une année ne dépasse jamais 60 et rien n'est calculé automatiquement (R-PBA24).
    pub async fn cpge_credits_attribuer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        annee: Uuid,
        credits: i16,
        instance: &str,
    ) -> Result<i32, EntDbError> {
        self.cpge_exiger(etab, acteur, role).await?;
        if !(0..=60).contains(&credits) {
            return Err(refus(
                "les crédits d'une année de CPGE sont compris entre 0 et 60",
            ));
        }
        let instance = instance.trim().to_string();
        if instance.is_empty() {
            return Err(refus("l'instance qui décide est obligatoire"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (version,): (i32,) = sqlx::query_as(
            "SELECT COALESCE(max(version), 0) + 1 FROM ent_cpge_credit_annuel WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3",
        )
        .bind(etab)
        .bind(eleve)
        .bind(annee)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_cpge_credit_annuel (id, etablissement_id, eleve_id, annee_id, version, credits, instance, decide_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(annee)
        .bind(version)
        .bind(credits)
        .bind(&instance)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        tx.commit().await.map_err(db)?;
        Ok(version)
    }

    /// L'étudiant connecté (compte rattaché à l'élève) voit **son** colloscope : les colles de son trinôme appartenant à un
    /// colloscope publié, à partir de `depuis` (colles reportées ou annulées comprises, avec le motif), sa propre note et son
    /// appréciation, ses camarades de trinôme à la date du jour et ses crédits de l'année du colloscope. Aucun droit de catalogue :
    /// le compte lie l'étudiant ; un compte sans élève ou sans trinôme obtient un colloscope vide. Jamais les notes des autres.
    pub async fn cpge_mon_colloscope(
        &self,
        etab: Uuid,
        user: Uuid,
        depuis: NaiveDate,
        aujourdhui: NaiveDate,
    ) -> Result<MonColloscope, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve: Option<(Uuid,)> = sqlx::query_as(
            "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(user)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((eleve,)) = eleve else {
            tx.commit().await.map_err(db)?;
            return Ok(MonColloscope {
                colles: Vec::new(),
                camarades: Vec::new(),
                credits: None,
            });
        };
        let colles = sqlx::query_as::<_, MaColle>(
            "SELECT c.id, t.numero AS trinome_numero, m.libelle AS matiere_libelle, \
                    NULLIF(btrim(p.nom || ' ' || COALESCE(p.prenom, '')), '') AS colleur_libelle, \
                    c.creneau_debut, c.duree_minutes, s.libelle AS salle_libelle, c.etat, c.motif_report, \
                    n.absent, n.note::float8 AS note, n.appreciation \
             FROM ent_cpge_trinome_membre tm \
             JOIN ent_cpge_trinome t ON t.etablissement_id = tm.etablissement_id AND t.id = tm.trinome_id \
             JOIN ent_cpge_colle c ON c.etablissement_id = tm.etablissement_id AND c.trinome_id = tm.trinome_id \
             JOIN ent_cpge_colloscope cs ON cs.etablissement_id = c.etablissement_id AND cs.id = c.colloscope_id AND cs.etat = 'publie' \
             LEFT JOIN ent_matiere m ON m.etablissement_id = c.etablissement_id AND m.id = c.matiere_id \
             LEFT JOIN ent_agent a ON a.etablissement_id = c.etablissement_id AND a.id = c.colleur_agent_id \
             LEFT JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
             LEFT JOIN ent_salle s ON s.etablissement_id = c.etablissement_id AND s.id = c.salle_id \
             LEFT JOIN LATERAL (SELECT absent, note, appreciation FROM ent_cpge_colle_note \
                                 WHERE etablissement_id = c.etablissement_id AND colle_id = c.id AND eleve_id = tm.eleve_id \
                                 ORDER BY version DESC LIMIT 1) n ON c.etat = 'faite' \
             WHERE tm.etablissement_id = $1 AND tm.eleve_id = $2 \
               AND c.etat IN ('prevue', 'faite', 'reportee', 'annulee') \
               AND (c.creneau_debut AT TIME ZONE 'Europe/Paris')::date >= $3 \
               AND tm.du <= (c.creneau_debut AT TIME ZONE 'Europe/Paris')::date \
               AND (tm.au IS NULL OR tm.au > (c.creneau_debut AT TIME ZONE 'Europe/Paris')::date) \
             ORDER BY c.creneau_debut, c.id",
        )
        .bind(etab)
        .bind(eleve)
        .bind(depuis)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let camarades: Vec<(String,)> = sqlx::query_as(
            "SELECT btrim(e.nom || ' ' || COALESCE(e.prenom, '')) FROM ent_cpge_trinome_membre moi \
             JOIN ent_cpge_trinome_membre m ON m.etablissement_id = moi.etablissement_id AND m.trinome_id = moi.trinome_id \
                  AND m.eleve_id <> moi.eleve_id AND m.du <= $3 AND (m.au IS NULL OR m.au > $3) \
             JOIN ent_eleve e ON e.id = m.eleve_id AND e.etablissement_id = m.etablissement_id \
             WHERE moi.etablissement_id = $1 AND moi.eleve_id = $2 AND moi.du <= $3 AND (moi.au IS NULL OR moi.au > $3) \
             ORDER BY 1",
        )
        .bind(etab)
        .bind(eleve)
        .bind(aujourdhui)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let credits: Option<(i16,)> = sqlx::query_as(
            "SELECT cr.credits FROM ent_cpge_credit_annuel cr \
             WHERE cr.etablissement_id = $1 AND cr.eleve_id = $2 \
               AND cr.annee_id = (SELECT cs.annee_id FROM ent_cpge_colloscope cs WHERE cs.etablissement_id = $1 AND cs.etat = 'publie' \
                                  AND cs.periode_du <= $3 ORDER BY cs.periode_au DESC LIMIT 1) \
             ORDER BY cr.version DESC LIMIT 1",
        )
        .bind(etab)
        .bind(eleve)
        .bind(aujourdhui)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(MonColloscope {
            colles,
            camarades: camarades.into_iter().map(|(c,)| c).collect(),
            credits: credits.map(|(c,)| c),
        })
    }

    /// Crédits courants (dernière décision) d'un étudiant pour une année.
    pub async fn cpge_credits(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        annee: Uuid,
    ) -> Result<Option<i16>, EntDbError> {
        self.cpge_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(i16,)> = sqlx::query_as(
            "SELECT credits FROM ent_cpge_credit_annuel WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 ORDER BY version DESC LIMIT 1",
        )
        .bind(etab)
        .bind(eleve)
        .bind(annee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(r.map(|(c,)| c))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn offre(k: u128, h: u32) -> OffreColle {
        OffreColle {
            matiere_id: Uuid::from_u128(1),
            colleur_agent_id: Uuid::from_u128(100 + k),
            creneau_debut: Utc.with_ymd_and_hms(2026, 10, 5, h, 0, 0).unwrap(),
            duree_minutes: 60,
            salle_id: None,
        }
    }

    #[test]
    fn rotation_sans_double_reservation_et_complete() {
        let tr: Vec<Uuid> = (1..=4).map(Uuid::from_u128).collect();
        let offres = [offre(1, 16), offre(2, 16), offre(3, 17)];
        let colles = proposer_rotation(&tr, &offres, 8).unwrap();
        assert_eq!(colles.len(), 24);
        assert!(
            !chevauchements(&colles),
            "aucun colleur ni trinôme en deux endroits"
        );
        // Sur quatre semaines, chaque trinôme passe chez chaque colleur.
        for t in &tr {
            for o in &offres {
                assert!(colles
                    .iter()
                    .take(12)
                    .any(|c| c.trinome_id == *t && c.colleur_agent_id == o.colleur_agent_id));
            }
        }
        // Les semaines avancent de sept jours.
        assert_eq!(
            colles[3].creneau_debut - colles[0].creneau_debut,
            Duration::weeks(1)
        );
    }

    #[test]
    fn rotation_refuse_les_entrees_impossibles() {
        let tr: Vec<Uuid> = (1..=2).map(Uuid::from_u128).collect();
        assert!(proposer_rotation(&[], &[offre(1, 16)], 3).is_none());
        assert!(proposer_rotation(&tr, &[], 3).is_none());
        assert!(
            proposer_rotation(&tr, &[offre(1, 16), offre(2, 16), offre(3, 17)], 3).is_none(),
            "plus d'offres que de trinômes"
        );
        assert!(proposer_rotation(&tr, &[offre(1, 16)], 0).is_none());
    }

    #[test]
    fn chevauchement_d_un_colleur_detecte() {
        let tr: Vec<Uuid> = (1..=2).map(Uuid::from_u128).collect();
        let mut a = proposer_rotation(&tr, &[offre(1, 16)], 1).unwrap();
        let mut b = a[0].clone();
        b.trinome_id = tr[1];
        b.creneau_debut += Duration::minutes(30);
        a.push(b);
        assert!(chevauchements(&a));
    }

    #[test]
    fn date_limite_au_31_decembre_de_la_rentree() {
        let d = NaiveDate::from_ymd_opt(2026, 9, 1).unwrap();
        assert_eq!(
            date_limite_inscription(d),
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()
        );
    }
}
