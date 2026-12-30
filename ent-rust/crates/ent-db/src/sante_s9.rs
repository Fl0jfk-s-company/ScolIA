//! Socle 34 santé, lot S9 : conservation, destruction et dossier de liaison (`34_SANTE.md` §10.14, §18, §30.3 ;
//! SAN-290, SAN-291 ; R-S25, R-S44). Migration 7500. **Aucune donnée de soins (N-2)** : le lot S5 reste exclu.
//!
//! - **Durées** (§18) : par catégorie et par établissement. Les valeurs de la conception (soumises au DPO, Q-S6) sont
//!   **proposées** à la saisie ; une catégorie n'est **jamais** proposée à la destruction tant que la direction ou le DPO
//!   n'a pas enregistré sa durée.
//! - **Échus** : liste calculée à la demande ; rien n'est détruit automatiquement. Un dossier **gelé** (contentieux,
//!   enquête…) ou d'un élève décédé n'est jamais proposé.
//! - **Destruction** (SAN-291) : revue puis confirmation par l'infirmière ou le médecin du cercle (la conception ne
//!   demande pas de seconde personne) ; le serveur recalcule et refuse si la liste a changé ; la ligne du journal est
//!   écrite **avant** la suppression et c'est elle qui l'autorise en base.
//! - **Journal** : ajout seul, identifiants opaques, sans contenu.
//! - **Dossier de liaison** (SAN-290) : composé à la demande, avec accord ; jamais conservé ; aucune adresse.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::{Action, Role};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::sante_s2::exiger_n1;
use crate::sante_s2c::{self as s2c, du_catalogue, SOIGNANTS};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const DONNEES_DETRUITES: &str = "sante.donnees_detruites";
    pub const LIAISON_PREPAREE: &str = "sante.liaison_preparee";
}

/// Mot à saisir pour confirmer une destruction.
pub const CONFIRMATION: &str = "DETRUIRE";
/// Lignes détruites en une fois, au plus.
pub const LIGNES_MAX: usize = 500;
/// Titulaires du cercle : la remplaçante ne détruit pas.
const TITULAIRES: [&str; 2] = ["infirmier", "medecin"];
pub const MOTIFS_GEL: [&str; 5] = [
    "contentieux",
    "enquete",
    "deces",
    "demande_famille",
    "autre",
];

pub struct Categorie {
    pub code: &'static str,
    pub libelle: &'static str,
    /// Durée par défaut en mois (§18) ; `None` : la conception n'en donne pas.
    pub defaut: Option<i32>,
    /// Point de départ du délai.
    pub depart: &'static str,
}

pub const CATEGORIES: [Categorie; 10] = [
    Categorie {
        code: "mouvements",
        libelle: "Passages et mouvements à l'infirmerie",
        defaut: Some(12),
        depart: "fin de l'année scolaire du passage",
    },
    Categorie {
        code: "urgences",
        libelle: "Passages avec appel des secours",
        defaut: Some(120),
        depart: "date des faits",
    },
    Categorie {
        code: "accidents",
        libelle: "Registre des accidents",
        defaut: Some(120),
        depart: "date de l'accident",
    },
    Categorie {
        code: "pai",
        libelle: "PAI (versions et signatures)",
        defaut: Some(12),
        depart: "fin ou retrait du PAI",
    },
    Categorie {
        code: "consignes",
        libelle: "Consignes de santé",
        defaut: Some(12),
        depart: "fin de validité ou retrait",
    },
    Categorie {
        code: "inaptitudes",
        libelle: "Inaptitudes à l'EPS",
        defaut: Some(12),
        depart: "fin de l'année scolaire de l'inaptitude",
    },
    Categorie {
        code: "vaccination",
        libelle: "Statut vaccinal d'admission",
        defaut: Some(0),
        depart: "sortie de l'établissement",
    },
    Categorie {
        code: "dossier",
        libelle: "Fiche santé, PAI et passages de l'ancien module",
        defaut: Some(12),
        depart: "sortie de l'établissement",
    },
    Categorie {
        code: "crises",
        libelle: "Cas de crise et évictions",
        defaut: None,
        depart: "clôture de la situation ou retour de l'élève",
    },
    Categorie {
        code: "acces",
        libelle: "Journal des accès santé",
        defaut: Some(36),
        depart: "date de l'accès",
    },
];

pub mod regles_conservation {
    use super::*;

    pub fn categorie(code: &str) -> Option<&'static Categorie> {
        CATEGORIES.iter().find(|c| c.code == code)
    }

    /// Durée réglable : 0 à 600 mois, ou aucune (jamais proposé).
    pub fn duree_valide(mois: Option<i32>) -> bool {
        mois.is_none_or(|m| (0..=600).contains(&m))
    }

    /// Une ligne que désigne une autre ligne non échue reste (chaîne des remplacements).
    pub fn garder_referencees(echues: &mut HashSet<Uuid>, liens: &[(Uuid, Uuid)]) {
        loop {
            let avant = echues.len();
            for (referencee, par) in liens {
                if !echues.contains(par) {
                    echues.remove(referencee);
                }
            }
            if echues.len() == avant {
                break;
            }
        }
    }
}

// ── Sources : (id, eleve_id, ancre) par catégorie ; `$1` = établissement ; `r(id, racine)` = dossiers fusionnés. ──

const SORTIE: &str = "(SELECT k.date_sortie FROM r r1 JOIN ent_eleve k ON k.etablissement_id = $1 AND k.id = r1.racine
                        WHERE r1.id = x.eleve_id)";

fn fin_annee(d: &str) -> String {
    format!("make_date(EXTRACT(YEAR FROM {d})::int + CASE WHEN EXTRACT(MONTH FROM {d}) >= 9 THEN 1 ELSE 0 END, 8, 31)")
}

fn source(code: &str) -> Option<String> {
    let fait = "COALESCE(x.arrivee_le, x.envoye_le, x.cree_le)::date";
    Some(match code {
        "mouvements" => format!(
            "SELECT x.id, x.eleve_id, {} AS ancre FROM ent_san_mouvement x
              WHERE x.etablissement_id = $1 AND x.secours_numero IS NULL", fin_annee(fait)),
        "urgences" => format!(
            "SELECT x.id, x.eleve_id, {fait} AS ancre FROM ent_san_mouvement x
              WHERE x.etablissement_id = $1 AND x.secours_numero IS NOT NULL"),
        "accidents" => "SELECT x.id, x.eleve_id, m.ancre FROM ent_san_accident x
               JOIN (SELECT accident_id, max(survenu_le)::date AS ancre FROM ent_san_accident
                      WHERE etablissement_id = $1 GROUP BY accident_id) m ON m.accident_id = x.accident_id
              WHERE x.etablissement_id = $1".to_string(),
        "pai" => format!(
            "SELECT x.id, x.eleve_id, CASE WHEN x.etat = 'retire' THEN x.retire_le::date ELSE COALESCE(x.au, {SORTIE}) END AS ancre
               FROM ent_san_pai x WHERE x.etablissement_id = $1"),
        "consignes" => format!(
            "SELECT x.id, x.eleve_id, COALESCE(LEAST(x.au, x.retire_le::date), {SORTIE}) AS ancre
               FROM ent_san_consigne x WHERE x.etablissement_id = $1"),
        "inaptitudes" => format!(
            "SELECT x.id, x.eleve_id, {} AS ancre FROM ent_san_inaptitude x WHERE x.etablissement_id = $1",
            fin_annee("COALESCE(x.levee_le, x.au)")),
        "vaccination" => format!(
            "SELECT x.id, x.eleve_id, {SORTIE} AS ancre FROM ent_san_vaccination_admission x WHERE x.etablissement_id = $1"),
        // Un instantané de PAI encore désigné par une version du registre retient le dossier : détruire le PAI d'abord.
        "dossier" => format!(
            "SELECT x.id, x.eleve_id, {SORTIE} AS ancre
               FROM (SELECT id, eleve_id FROM ent_fiche_sante WHERE etablissement_id = $1
                     UNION ALL SELECT id, eleve_id FROM ent_infirmerie_passage WHERE etablissement_id = $1
                     UNION ALL SELECT id, eleve_id FROM ent_pai WHERE etablissement_id = $1) x
              WHERE NOT EXISTS (SELECT 1 FROM ent_san_pai_version v
                                  JOIN ent_pai_version_instantane i ON i.id = v.instantane_id
                                 WHERE v.etablissement_id = $1
                                   AND (i.eleve_id = x.eleve_id
                                        OR i.pai_id IN (SELECT p.id FROM ent_pai p
                                                         WHERE p.etablissement_id = $1 AND p.eleve_id = x.eleve_id)))"),
        "crises" => "SELECT x.id, x.eleve_id, c.close_le::date AS ancre FROM ent_san_crise_cas x
               JOIN ent_san_crise c ON c.etablissement_id = x.etablissement_id AND c.id = x.crise_id
              WHERE x.etablissement_id = $1
             UNION ALL
             SELECT id, eleve_id, retour_le AS ancre FROM ent_san_eviction WHERE etablissement_id = $1".to_string(),
        "acces" => "SELECT x.id, x.eleve_id, x.le::date AS ancre FROM ent_san_acces x WHERE x.etablissement_id = $1".to_string(),
        _ => return None,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct DureeVue {
    pub categorie: &'static str,
    pub libelle: &'static str,
    pub depart: &'static str,
    /// Durée fixée par l'établissement ; `None` : jamais proposé à la destruction.
    pub mois: Option<i32>,
    pub defaut: Option<i32>,
    pub fixee_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FixerDuree {
    pub categorie: String,
    pub mois: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneEchue {
    pub categorie: &'static str,
    pub libelle: &'static str,
    /// `None` : accès sans élève désigné.
    pub eleve_id: Option<Uuid>,
    pub nom: String,
    pub prenom: String,
    pub nb: i64,
    /// Plus récent des points de départ du délai.
    pub reference_max: NaiveDate,
}

#[derive(Debug, Clone, Serialize)]
pub struct Echus {
    pub lignes: Vec<LigneEchue>,
    /// Lignes au-delà de `LIGNES_MAX`, non listées.
    pub autres: usize,
    /// Pièces détruites en base dont l'effacement au magasin reste à faire.
    pub objets_en_attente: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LigneADetruire {
    pub categorie: String,
    pub eleve_id: Option<Uuid>,
    /// Nombre vu à la revue : la destruction est refusée s'il a changé.
    pub nb: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Detruire {
    pub confirmation: String,
    pub lignes: Vec<LigneADetruire>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Detruit {
    pub lot_id: Uuid,
    pub lignes: usize,
    pub enregistrements: i64,
    pub objets_en_attente: i64,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct DestructionVue {
    pub id: Uuid,
    pub lot_id: Uuid,
    pub categorie: String,
    pub eleve_id: Option<Uuid>,
    pub nb_lignes: i32,
    pub reference_max: NaiveDate,
    pub duree_mois: i32,
    pub confirme_par: Uuid,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct GelVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub motif: String,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PoserGel {
    pub eleve_id: Uuid,
    pub motif: String,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct TitulaireVue {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: String,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LiaisonTrace {
    pub accord_de: String,
    pub accord_le: NaiveDate,
    pub destinataire: String,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccordsLiaison {
    pub majeur: bool,
    pub titulaires: Vec<TitulaireVue>,
    pub historique: Vec<LiaisonTrace>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PreparerLiaison {
    /// `titulaire` ou `eleve_majeur`.
    pub accord_de: String,
    pub personne_id: Option<Uuid>,
    pub accord_le: Option<NaiveDate>,
    /// `famille` ou `infirmiere` (nouvel établissement).
    pub destinataire: String,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LiaisonPai {
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub sorties: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiaisonConsigne {
    pub libelle: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LiaisonVaccination {
    pub statut: String,
    pub echeance: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LiaisonInaptitude {
    pub nature: String,
    pub incapacites: Vec<String>,
    pub du: NaiveDate,
    pub au: NaiveDate,
}

/// Contenu du dossier de liaison : PAI, consignes, vaccination, inaptitude en cours. Ni adresse, ni passage, ni motif.
#[derive(Debug, Clone, Serialize)]
pub struct DossierLiaison {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub date_naissance: Option<NaiveDate>,
    pub prepare_le: NaiveDate,
    pub destinataire: String,
    pub pai: Vec<LiaisonPai>,
    pub consignes: Vec<LiaisonConsigne>,
    pub vaccination: Option<LiaisonVaccination>,
    pub inaptitudes: Vec<LiaisonInaptitude>,
}

impl PgEnt {
    /// Infirmière ou médecin titulaire du cercle : revue, destruction. N-1 exigé.
    async fn s9_titulaire(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        exiger_n1(conn, etab).await?;
        if s2c::soignant_du_cercle(conn, etab, acteur, &TITULAIRES).await? {
            return Ok(());
        }
        Err(EntDbError::Forbidden)
    }

    /// Cercle (`cercle`), direction (`gerer`) ou DPO (`attester`).
    #[allow(clippy::too_many_arguments)]
    async fn s9_un_de(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cercle: &[&str],
        actions: &[Action],
    ) -> Result<(), EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        exiger_n1(conn, etab).await?;
        if !cercle.is_empty() && s2c::soignant_du_cercle(conn, etab, acteur, cercle).await? {
            return Ok(());
        }
        for a in actions {
            if self
                .a_action_etablissement_conn(conn, etab, acteur, role, *a)
                .await?
            {
                return Ok(());
            }
        }
        Err(EntDbError::Forbidden)
    }

    async fn s9_reglages(conn: &mut PgConnection, etab: Uuid) -> Result<Vec<DureeVue>, EntDbError> {
        let fixees: Vec<(String, Option<i32>, DateTime<Utc>)> = sqlx::query_as(
            "SELECT DISTINCT ON (categorie) categorie, mois, cree_le FROM ent_san_conservation
              WHERE etablissement_id = $1 ORDER BY categorie, cree_le DESC, id",
        )
        .bind(etab)
        .fetch_all(conn)
        .await
        .map_err(db)?;
        Ok(CATEGORIES
            .iter()
            .map(|c| {
                let f = fixees.iter().find(|(code, _, _)| code == c.code);
                DureeVue {
                    categorie: c.code,
                    libelle: c.libelle,
                    depart: c.depart,
                    // Rien n'est proposé tant que l'établissement n'a pas fixé la durée lui-même.
                    mois: f.and_then(|x| x.1),
                    defaut: c.defaut,
                    fixee_le: f.map(|x| x.2),
                }
            })
            .collect())
    }

    /// Durées de conservation appliquées.
    pub async fn sante_conservation_durees_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<DureeVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s9_un_de(
            &mut tx,
            etab,
            acteur,
            role,
            &SOIGNANTS,
            &[Action::SanteModuleGerer, Action::SanteModuleAttester],
        )
        .await?;
        let v = Self::s9_reglages(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Fixer une durée (direction ou DPO) : une nouvelle ligne, l'ancienne reste en historique.
    pub async fn sante_conservation_fixer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        f: FixerDuree,
    ) -> Result<Vec<DureeVue>, EntDbError> {
        if regles_conservation::categorie(&f.categorie).is_none() {
            return Err(refus(
                RefusMetier::Invalide,
                "Catégorie de données inconnue.",
            ));
        }
        if !regles_conservation::duree_valide(f.mois) {
            return Err(refus(
                RefusMetier::Invalide,
                "Durée : 0 à 600 mois, ou aucune.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s9_un_de(
            &mut tx,
            etab,
            acteur,
            role,
            &[],
            &[Action::SanteModuleGerer, Action::SanteModuleAttester],
        )
        .await?;
        sqlx::query(
            "INSERT INTO ent_san_conservation (id, etablissement_id, categorie, mois, fixe_par)
                     VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(&f.categorie)
        .bind(f.mois)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let v = Self::s9_reglages(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Lignes échues d'une catégorie : (id, élève, ancre). `un` : restreindre à un élève (ou aux lignes sans élève).
    async fn s9_echues(
        conn: &mut PgConnection,
        etab: Uuid,
        code: &str,
        mois: i32,
        jour: NaiveDate,
        un: Option<Option<Uuid>>,
    ) -> Result<Vec<(Uuid, Option<Uuid>, NaiveDate)>, EntDbError> {
        let src = source(code).ok_or_else(introuvable)?;
        let sql = format!(
            "WITH RECURSIVE r(id, racine) AS (
                 SELECT id, id FROM ent_eleve WHERE etablissement_id = $1 AND fusionne_dans IS NULL
                 UNION ALL
                 SELECT e.id, r.racine FROM ent_eleve e JOIN r ON e.fusionne_dans = r.id WHERE e.etablissement_id = $1),
             c AS ({src})
             SELECT c.id, c.eleve_id, c.ancre FROM c LEFT JOIN r ON r.id = c.eleve_id
              WHERE c.ancre IS NOT NULL AND (c.ancre + make_interval(months => $2))::date < $3
                AND ($5 = false OR c.eleve_id IS NOT DISTINCT FROM $4)
                AND NOT EXISTS (SELECT 1 FROM ent_san_gel g JOIN r r2 ON r2.id = g.eleve_id
                                 WHERE g.etablissement_id = $1 AND g.leve_le IS NULL AND r2.racine = r.racine)
                AND NOT EXISTS (SELECT 1 FROM ent_eleve_scolarisation s JOIN r r3 ON r3.id = s.eleve_id
                                 WHERE s.etablissement_id = $1 AND s.motif_sortie = 'deces' AND r3.racine = r.racine)");
        let mut v: Vec<(Uuid, Option<Uuid>, NaiveDate)> = sqlx::query_as(&sql)
            .bind(etab)
            .bind(mois)
            .bind(jour)
            .bind(un.flatten())
            .bind(un.is_some())
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
        if code == "inaptitudes" {
            let liens: Vec<(Uuid, Uuid)> = sqlx::query_as(
                "SELECT remplace_id, id FROM ent_san_inaptitude WHERE etablissement_id = $1 AND remplace_id IS NOT NULL")
                .bind(etab)
                .fetch_all(conn)
                .await
                .map_err(db)?;
            let mut ids: HashSet<Uuid> = v.iter().map(|x| x.0).collect();
            regles_conservation::garder_referencees(&mut ids, &liens);
            v.retain(|x| ids.contains(&x.0));
        }
        Ok(v)
    }

    async fn s9_objets_en_attente(conn: &mut PgConnection, etab: Uuid) -> Result<i64, EntDbError> {
        sqlx::query_scalar("SELECT count(*) FROM ent_san_destruction_objet WHERE etablissement_id = $1 AND supprime_le IS NULL")
            .bind(etab)
            .fetch_one(conn)
            .await
            .map_err(db)
    }

    /// Les données arrivées à échéance, par catégorie et par élève (à revoir avant destruction). Tracé.
    pub async fn sante_conservation_echus_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Echus, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s9_titulaire(&mut tx, etab, acteur, role).await?;
        let jour = s2c::jour_etab(&mut tx, etab).await?;
        let reglages = Self::s9_reglages(&mut tx, etab).await?;
        let mut lignes = Vec::new();
        for d in &reglages {
            let Some(mois) = d.mois else { continue };
            let mut groupes: BTreeMap<Option<Uuid>, (i64, NaiveDate)> = BTreeMap::new();
            for (_, eleve, ancre) in
                Self::s9_echues(&mut tx, etab, d.categorie, mois, jour, None).await?
            {
                let g = groupes.entry(eleve).or_insert((0, ancre));
                g.0 += 1;
                g.1 = g.1.max(ancre);
            }
            lignes.extend(
                groupes
                    .into_iter()
                    .map(|(eleve_id, (nb, reference_max))| LigneEchue {
                        categorie: d.categorie,
                        libelle: d.libelle,
                        eleve_id,
                        nom: String::new(),
                        prenom: String::new(),
                        nb,
                        reference_max,
                    }),
            );
        }
        let autres = lignes.len().saturating_sub(LIGNES_MAX);
        lignes.truncate(LIGNES_MAX);
        let ids: Vec<Uuid> = lignes.iter().filter_map(|l| l.eleve_id).collect();
        let noms: HashMap<Uuid, (String, String)> = sqlx::query_as::<_, (Uuid, String, String)>(
            "SELECT id, nom, prenom FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY ($2)",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .map(|(id, n, p)| (id, (n, p)))
        .collect();
        for l in &mut lignes {
            if let Some((n, p)) = l.eleve_id.and_then(|i| noms.get(&i)) {
                l.nom = n.clone();
                l.prenom = p.clone();
            }
        }
        let objets_en_attente = Self::s9_objets_en_attente(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        self.tracer_acces_sante(etab, acteur, role, None, "conservation")
            .await?;
        Ok(Echus {
            lignes,
            autres,
            objets_en_attente,
        })
    }

    async fn s9_executer(
        conn: &mut PgConnection,
        etab: Uuid,
        sql: &str,
        ids: &[Uuid],
    ) -> Result<(), EntDbError> {
        sqlx::query(sql)
            .bind(etab)
            .bind(ids)
            .execute(conn)
            .await
            .map_err(db)?;
        Ok(())
    }

    /// Inscrit les lignes visées : les lignes échues, les versions des PAI, les instantanés de l'ancien module.
    async fn s9_designer(
        conn: &mut PgConnection,
        etab: Uuid,
        destruction: Uuid,
        code: &str,
        eleve: Option<Uuid>,
        ids: &[Uuid],
    ) -> Result<(), EntDbError> {
        sqlx::query(
            "INSERT INTO ent_san_destruction_cible (destruction_id, etablissement_id, cible_id)
             SELECT $2, $1, c.id FROM (
                 SELECT unnest($3::uuid[]) AS id
                 UNION SELECT v.id FROM ent_san_pai_version v
                        WHERE $5 = 'pai' AND v.etablissement_id = $1 AND v.pai_id = ANY ($3)
                 UNION SELECT i.id FROM ent_pai_version_instantane i
                        WHERE $5 = 'dossier' AND i.etablissement_id = $1 AND (i.eleve_id = $4 OR i.pai_id IN
                              (SELECT p.id FROM ent_pai p WHERE p.etablissement_id = $1 AND p.eleve_id = $4))) c")
            .bind(etab)
            .bind(destruction)
            .bind(ids)
            .bind(eleve)
            .bind(code)
            .execute(conn)
            .await
            .map_err(db)?;
        Ok(())
    }

    /// Supprime les lignes échues d'une catégorie ; les enfants d'abord.
    async fn s9_supprimer(
        conn: &mut PgConnection,
        etab: Uuid,
        lot: Uuid,
        code: &str,
        eleve: Option<Uuid>,
        ids: &[Uuid],
    ) -> Result<(), EntDbError> {
        let requetes: &[&str] = match code {
            "mouvements" | "urgences" => &[
                "DELETE FROM ent_san_appel_famille WHERE etablissement_id = $1 AND mouvement_id = ANY ($2)",
                "DELETE FROM ent_san_remise WHERE etablissement_id = $1 AND mouvement_id = ANY ($2)",
                "DELETE FROM ent_san_presentation_refusee WHERE etablissement_id = $1 AND mouvement_id = ANY ($2)",
                "DELETE FROM ent_san_mouvement_correction WHERE etablissement_id = $1 AND mouvement_id = ANY ($2)",
                "DELETE FROM ent_san_mouvement_mesure WHERE etablissement_id = $1 AND mouvement_id = ANY ($2)",
                "DELETE FROM ent_san_mouvement WHERE etablissement_id = $1 AND id = ANY ($2)",
            ],
            "accidents" => &["DELETE FROM ent_san_accident WHERE etablissement_id = $1 AND id = ANY ($2)"],
            "pai" => &[
                "DELETE FROM ent_san_pai_signature WHERE etablissement_id = $1 AND version_id IN
                    (SELECT id FROM ent_san_pai_version WHERE etablissement_id = $1 AND pai_id = ANY ($2))",
                "DELETE FROM ent_san_pai_opposition WHERE etablissement_id = $1 AND version_id IN
                    (SELECT id FROM ent_san_pai_version WHERE etablissement_id = $1 AND pai_id = ANY ($2))",
                "DELETE FROM ent_san_pai_version_consigne WHERE etablissement_id = $1 AND version_id IN
                    (SELECT id FROM ent_san_pai_version WHERE etablissement_id = $1 AND pai_id = ANY ($2))",
                "DELETE FROM ent_san_pai_ordonnance WHERE etablissement_id = $1 AND pai_id = ANY ($2)",
                "DELETE FROM ent_san_pai_reconduction WHERE etablissement_id = $1 AND pai_id = ANY ($2)",
                "DELETE FROM ent_san_pai_formation WHERE etablissement_id = $1 AND pai_id = ANY ($2)",
                "DELETE FROM ent_san_pai_version WHERE etablissement_id = $1 AND pai_id = ANY ($2)",
                "DELETE FROM ent_san_pai WHERE etablissement_id = $1 AND id = ANY ($2)",
            ],
            "consignes" => &[
                "DELETE FROM ent_san_consigne_audience WHERE etablissement_id = $1 AND consigne_id = ANY ($2)",
                "DELETE FROM ent_san_consigne WHERE etablissement_id = $1 AND id = ANY ($2)",
            ],
            "inaptitudes" => &["DELETE FROM ent_san_inaptitude WHERE etablissement_id = $1 AND id = ANY ($2)"],
            "vaccination" => &["DELETE FROM ent_san_vaccination_admission WHERE etablissement_id = $1 AND id = ANY ($2)"],
            "crises" => &[
                "DELETE FROM ent_san_crise_contacts WHERE etablissement_id = $1 AND cas_id = ANY ($2)",
                "DELETE FROM ent_san_crise_cas WHERE etablissement_id = $1 AND id = ANY ($2)",
                "DELETE FROM ent_san_eviction WHERE etablissement_id = $1 AND id = ANY ($2)",
            ],
            "acces" => &["DELETE FROM ent_san_acces WHERE etablissement_id = $1 AND id = ANY ($2)"],
            "dossier" => {
                let eleve = eleve.ok_or_else(introuvable)?;
                return Self::s9_supprimer_dossier(conn, etab, lot, eleve).await;
            }
            _ => return Err(introuvable()),
        };
        for r in requetes {
            Self::s9_executer(conn, etab, r, ids).await?;
        }
        Ok(())
    }

    /// Ancien module (fiche santé, PAI, pièces, passages) d'un élève sorti ; les clés des pièces sont mises en attente
    /// d'effacement au magasin.
    async fn s9_supprimer_dossier(
        conn: &mut PgConnection,
        etab: Uuid,
        lot: Uuid,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        let pais: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_pai WHERE etablissement_id = $1 AND eleve_id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let cles: Vec<Option<String>> = sqlx::query_scalar(
            "DELETE FROM ent_pai_piece WHERE etablissement_id = $1 AND (eleve_id = $2 OR pai_id = ANY ($3))
             RETURNING storage_key")
            .bind(etab)
            .bind(eleve)
            .bind(&pais)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
        for cle in cles.into_iter().flatten() {
            sqlx::query("INSERT INTO ent_san_destruction_objet (id, etablissement_id, lot_id, cle_objet) VALUES ($1, $2, $3, $4)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(lot)
                .bind(cle)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
        }
        for r in [
            "DELETE FROM ent_infirmerie_passage_correction WHERE etablissement_id = $1 AND passage_id IN
                (SELECT id FROM ent_infirmerie_passage WHERE etablissement_id = $1 AND eleve_id = $2)",
            "DELETE FROM ent_infirmerie_passage WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_pai_signature WHERE etablissement_id = $1 AND (eleve_id = $2 OR pai_id IN
                (SELECT id FROM ent_pai WHERE etablissement_id = $1 AND eleve_id = $2))",
            "DELETE FROM ent_pai_version_instantane WHERE etablissement_id = $1 AND (eleve_id = $2 OR pai_id IN
                (SELECT id FROM ent_pai WHERE etablissement_id = $1 AND eleve_id = $2))",
            "DELETE FROM ent_pai WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_fiche_sante WHERE etablissement_id = $1 AND eleve_id = $2",
        ] {
            sqlx::query(r).bind(etab).bind(eleve).execute(&mut *conn).await.map_err(db)?;
        }
        Ok(())
    }

    /// Détruire les données revues et confirmées (SAN-291). Tout ou rien.
    pub async fn sante_conservation_detruire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        d: Detruire,
    ) -> Result<Detruit, EntDbError> {
        if d.confirmation != CONFIRMATION {
            return Err(refus(
                RefusMetier::Invalide,
                "Destruction non confirmée : saisissez DETRUIRE.",
            ));
        }
        if d.lignes.is_empty() || d.lignes.len() > LIGNES_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "Choisissez de 1 à 500 lignes.",
            ));
        }
        let mut vues = HashSet::new();
        if !d
            .lignes
            .iter()
            .all(|l| vues.insert((l.categorie.clone(), l.eleve_id)))
        {
            return Err(refus(RefusMetier::Invalide, "Une ligne est en double."));
        }
        if d.lignes
            .iter()
            .any(|l| l.eleve_id.is_none() && l.categorie != "acces")
        {
            return Err(refus(RefusMetier::Invalide, "Élève manquant."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s9_titulaire(&mut tx, etab, acteur, role).await?;
        // Une destruction (ou un gel) à la fois par établissement.
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('ent_san_destruction:' || $1::text, 0))",
        )
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let jour = s2c::jour_etab(&mut tx, etab).await?;
        let reglages = Self::s9_reglages(&mut tx, etab).await?;
        let lot = Uuid::new_v4();
        let mut total = 0i64;
        // Ordre des catégories : le PAI du registre avant l'ancien dossier qu'il désigne.
        let mut lignes = d.lignes.clone();
        lignes.sort_by_key(|l| {
            CATEGORIES
                .iter()
                .position(|c| c.code == l.categorie)
                .unwrap_or(usize::MAX)
        });
        for l in &lignes {
            let reglage = reglages
                .iter()
                .find(|r| r.categorie == l.categorie)
                .ok_or_else(|| refus(RefusMetier::Invalide, "Catégorie de données inconnue."))?;
            let Some(mois) = reglage.mois else {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Aucune durée n'est fixée pour cette catégorie.",
                ));
            };
            let cibles = Self::s9_echues(
                &mut tx,
                etab,
                reglage.categorie,
                mois,
                jour,
                Some(l.eleve_id),
            )
            .await?;
            let nb = cibles.len() as i64;
            let Some(reference_max) = cibles.iter().map(|c| c.2).max() else {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Ces données ne sont plus à détruire : revoyez la liste.",
                ));
            };
            if nb != l.nb {
                return Err(refus(
                    RefusMetier::Conflit,
                    "La liste a changé depuis la revue : revoyez-la.",
                ));
            }
            // La ligne du journal et ses cibles d'abord : elles seules autorisent la suppression en base.
            let destruction = Uuid::new_v4();
            sqlx::query("INSERT INTO ent_san_destruction (id, etablissement_id, lot_id, categorie, eleve_id, nb_lignes,
                                                          reference_max, duree_mois, confirme_par)
                         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)")
                .bind(destruction)
                .bind(etab)
                .bind(lot)
                .bind(reglage.categorie)
                .bind(l.eleve_id)
                .bind(nb as i32)
                .bind(reference_max)
                .bind(mois)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            let ids: Vec<Uuid> = cibles.iter().map(|c| c.0).collect();
            Self::s9_designer(
                &mut tx,
                etab,
                destruction,
                reglage.categorie,
                l.eleve_id,
                &ids,
            )
            .await?;
            Self::s9_supprimer(&mut tx, etab, lot, reglage.categorie, l.eleve_id, &ids).await?;
            total += nb;
        }
        s2c::evenement(
            &mut tx,
            etab,
            types::DONNEES_DETRUITES,
            lot,
            None,
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        // Les pièces s'effacent au magasin après la validation ; un échec reste en attente et se rejoue.
        let objets_en_attente = self.s9_effacer_objets(etab).await?;
        Ok(Detruit {
            lot_id: lot,
            lignes: lignes.len(),
            enregistrements: total,
            objets_en_attente,
        })
    }

    async fn s9_effacer_objets(&self, etab: Uuid) -> Result<i64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let attente: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, cle_objet FROM ent_san_destruction_objet
              WHERE etablissement_id = $1 AND supprime_le IS NULL ORDER BY cree_le, id LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        for (id, cle) in attente {
            if let Err(e) = self.objet_supprimer(&cle).await {
                tracing::error!(error = %e, "destruction santé : objet non effacé, à rejouer");
                continue;
            }
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query("UPDATE ent_san_destruction_objet SET supprime_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            crate::objets::marquer_objet_supprime(&mut *tx, etab, &cle).await?;
            tx.commit().await.map_err(db)?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let reste = Self::s9_objets_en_attente(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(reste)
    }

    /// Rejouer l'effacement des pièces restées au magasin. Rend le nombre encore en attente.
    pub async fn sante_conservation_effacer_objets_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<i64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s9_titulaire(&mut tx, etab, acteur, role).await?;
        tx.commit().await.map_err(db)?;
        self.s9_effacer_objets(etab).await
    }

    /// Journal des destructions (cercle et DPO) : identifiants opaques, aucun contenu.
    pub async fn sante_destructions_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<DestructionVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s9_un_de(
            &mut tx,
            etab,
            acteur,
            role,
            &SOIGNANTS,
            &[Action::SanteModuleAttester],
        )
        .await?;
        let v = sqlx::query_as(
            "SELECT id, lot_id, categorie, eleve_id, nb_lignes, reference_max, duree_mois, confirme_par, cree_le
               FROM ent_san_destruction WHERE etablissement_id = $1 ORDER BY cree_le DESC, id LIMIT 500")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Gels ────────────────────────────────────────────────────────────────────────────────────────────────

    async fn s9_gels(conn: &mut PgConnection, etab: Uuid) -> Result<Vec<GelVue>, EntDbError> {
        sqlx::query_as(
            "SELECT g.id, g.eleve_id, e.nom, e.prenom, g.motif, g.cree_le FROM ent_san_gel g
               JOIN ent_eleve e ON e.etablissement_id = g.etablissement_id AND e.id = g.eleve_id
              WHERE g.etablissement_id = $1 AND g.leve_le IS NULL ORDER BY e.nom, e.prenom",
        )
        .bind(etab)
        .fetch_all(conn)
        .await
        .map_err(db)
    }

    pub async fn sante_gels_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<GelVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s9_un_de(
            &mut tx,
            etab,
            acteur,
            role,
            &TITULAIRES,
            &[Action::SanteModuleGerer],
        )
        .await?;
        let v = Self::s9_gels(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Geler un dossier : plus rien de cet élève n'est proposé ni détruit.
    pub async fn sante_gel_poser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        g: PoserGel,
    ) -> Result<Vec<GelVue>, EntDbError> {
        if !MOTIFS_GEL.contains(&g.motif.as_str()) {
            return Err(refus(RefusMetier::Invalide, "Motif de gel inconnu."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s9_un_de(
            &mut tx,
            etab,
            acteur,
            role,
            &TITULAIRES,
            &[Action::SanteModuleGerer],
        )
        .await?;
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('ent_san_destruction:' || $1::text, 0))",
        )
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(g.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        let r = sqlx::query("INSERT INTO ent_san_gel (id, etablissement_id, eleve_id, motif, pose_par) VALUES ($1, $2, $3, $4, $5)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(g.eleve_id)
            .bind(&g.motif)
            .bind(acteur)
            .execute(&mut *tx)
            .await;
        if let Err(e) = r {
            if e.as_database_error()
                .is_some_and(|d| d.is_unique_violation())
            {
                return Err(refus(RefusMetier::Conflit, "Ce dossier est déjà gelé."));
            }
            return Err(db(e));
        }
        let v = Self::s9_gels(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn sante_gel_lever_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<GelVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s9_un_de(
            &mut tx,
            etab,
            acteur,
            role,
            &TITULAIRES,
            &[Action::SanteModuleGerer],
        )
        .await?;
        let n = sqlx::query(
            "UPDATE ent_san_gel SET leve_le = now(), leve_par = $3
                              WHERE etablissement_id = $1 AND id = $2 AND leve_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        let v = Self::s9_gels(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Dossier de liaison ──────────────────────────────────────────────────────────────────────────────────

    async fn s9_majeur_et_eleve(
        conn: &mut PgConnection,
        etab: Uuid,
        eleve: Uuid,
    ) -> Result<(bool, String, String, Option<NaiveDate>), EntDbError> {
        let (nom, prenom, naissance): (String, String, Option<NaiveDate>) = sqlx::query_as(
            "SELECT nom, prenom, date_naissance FROM ent_eleve
              WHERE etablissement_id = $1 AND id = $2 AND fusionne_dans IS NULL",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let majeur: bool =
            sqlx::query_scalar("SELECT ent_internat_eleve_majeur($1, $2, ent_aujourdhui_etab($1))")
                .bind(etab)
                .bind(eleve)
                .fetch_one(conn)
                .await
                .map_err(db)?;
        Ok((majeur, nom, prenom, naissance))
    }

    /// Qui peut donner l'accord : l'élève majeur, sinon un titulaire de l'autorité parentale sans interdiction.
    async fn s9_titulaires(
        conn: &mut PgConnection,
        etab: Uuid,
        eleve: Uuid,
    ) -> Result<Vec<TitulaireVue>, EntDbError> {
        sqlx::query_as(
            "SELECT DISTINCT p.id AS personne_id, p.nom, COALESCE(p.prenom, '') AS prenom FROM ent_eleve_lien_actif l
               JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
              WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.autorite_parentale
                AND NOT EXISTS (SELECT 1 FROM ent_lien_interdictions(l.etablissement_id, l.eleve_id, l.id, l.personne_id,
                                                                     l.created_at, now(), true))
              ORDER BY 2, 3")
            .bind(etab)
            .bind(eleve)
            .fetch_all(conn)
            .await
            .map_err(db)
    }

    /// Accords possibles et liaisons déjà préparées pour un élève.
    pub async fn sante_liaison_accords_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<AccordsLiaison, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s9_un_de(&mut tx, etab, acteur, role, &SOIGNANTS, &[])
            .await?;
        let (majeur, ..) = Self::s9_majeur_et_eleve(&mut tx, etab, eleve_id).await?;
        let titulaires = if majeur {
            vec![]
        } else {
            Self::s9_titulaires(&mut tx, etab, eleve_id).await?
        };
        let historique = sqlx::query_as(
            "SELECT accord_de, accord_le, destinataire, cree_le FROM ent_san_liaison
              WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY cree_le DESC",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.tracer_acces_sante(etab, acteur, role, Some(eleve_id), "liaison")
            .await?;
        Ok(AccordsLiaison {
            majeur,
            titulaires,
            historique,
        })
    }

    /// Préparer le dossier de liaison (SAN-290), avec accord : la trace reste, le contenu n'est pas conservé.
    pub async fn sante_liaison_preparer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        p: PreparerLiaison,
    ) -> Result<DossierLiaison, EntDbError> {
        if !["famille", "infirmiere"].contains(&p.destinataire.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "Destinataire : la famille ou l'infirmière du nouvel établissement.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s9_un_de(&mut tx, etab, acteur, role, &SOIGNANTS, &[])
            .await?;
        let (majeur, nom, prenom, date_naissance) =
            Self::s9_majeur_et_eleve(&mut tx, etab, eleve_id).await?;
        let accord_ok = if majeur {
            p.accord_de == "eleve_majeur" && p.personne_id.is_none()
        } else {
            p.accord_de == "titulaire"
                && match p.personne_id {
                    Some(x) => Self::s9_titulaires(&mut tx, etab, eleve_id)
                        .await?
                        .iter()
                        .any(|t| t.personne_id == x),
                    None => false,
                }
        };
        if !accord_ok {
            return Err(refus(RefusMetier::Interdit,
                "Accord requis : celui de l'élève majeur, sinon d'un titulaire de l'autorité parentale."));
        }
        let jour = s2c::jour_etab(&mut tx, etab).await?;
        let accord_le = p.accord_le.unwrap_or(jour);
        if accord_le > jour {
            return Err(refus(
                RefusMetier::Invalide,
                "L'accord n'est pas daté dans le futur.",
            ));
        }
        let dossiers = s2c::dossiers_de(&mut tx, etab, eleve_id).await?;
        let pai: Vec<LiaisonPai> = sqlx::query_as(
            "SELECT p.du, p.au, v.sorties FROM ent_san_pai p
               LEFT JOIN ent_san_pai_version v ON v.etablissement_id = p.etablissement_id AND v.pai_id = p.id
                     AND v.version = p.version_en_vigueur
              WHERE p.etablissement_id = $1 AND p.eleve_id = ANY ($2) AND p.etat = 'en_vigueur'
                AND (p.au IS NULL OR p.au >= $3) ORDER BY p.du")
            .bind(etab)
            .bind(&dossiers)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let consignes: Vec<(String, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(&format!(
            "SELECT c.code, c.du, c.au FROM ent_san_consigne c
              WHERE c.etablissement_id = $1 AND c.eleve_id = ANY ($2) AND {} ORDER BY c.code",
            s2c::en_vigueur("$3")
        ))
        .bind(etab)
        .bind(&dossiers)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let vaccination: Option<LiaisonVaccination> = sqlx::query_as(
            "SELECT statut, echeance FROM ent_san_vaccination_admission
              WHERE etablissement_id = $1 AND eleve_id = ANY ($2) ORDER BY saisi_le DESC, id LIMIT 1")
            .bind(etab)
            .bind(&dossiers)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let inaptitudes: Vec<LiaisonInaptitude> = sqlx::query_as(
            "SELECT i.nature, i.incapacites, i.du, i.au FROM ent_san_inaptitude i
              WHERE i.etablissement_id = $1 AND i.eleve_id = ANY ($2) AND i.au >= $3
                AND (i.levee_le IS NULL OR i.levee_le > $3)
                AND NOT EXISTS (SELECT 1 FROM ent_san_inaptitude n
                                 WHERE n.etablissement_id = i.etablissement_id AND n.remplace_id = i.id)
              ORDER BY i.du")
            .bind(etab)
            .bind(&dossiers)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("INSERT INTO ent_san_liaison (id, etablissement_id, eleve_id, accord_de, personne_id, accord_le,
                                                  destinataire, prepare_par)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(eleve_id)
            .bind(&p.accord_de)
            .bind(p.personne_id)
            .bind(accord_le)
            .bind(&p.destinataire)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        s2c::evenement(
            &mut tx,
            etab,
            types::LIAISON_PREPAREE,
            eleve_id,
            Some(eleve_id),
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        // Fail-closed : tracé avant d'être servi.
        self.tracer_acces_sante(etab, acteur, role, Some(eleve_id), "liaison")
            .await?;
        Ok(DossierLiaison {
            eleve_id,
            nom,
            prenom,
            date_naissance,
            prepare_le: jour,
            destinataire: p.destinataire,
            pai,
            consignes: consignes
                .into_iter()
                .map(|(code, du, au)| LiaisonConsigne {
                    libelle: du_catalogue(&code)
                        .map(|c| c.libelle)
                        .unwrap_or("Consigne")
                        .to_string(),
                    du,
                    au,
                })
                .collect(),
            vaccination,
            inaptitudes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_categorie_a_une_source_et_les_durees_sont_celles_de_la_conception() {
        assert!(CATEGORIES.iter().all(|c| source(c.code).is_some()));
        assert!(source("inconnue").is_none());
        let d = |c: &str| regles_conservation::categorie(c).unwrap().defaut;
        assert_eq!(
            (d("mouvements"), d("urgences"), d("acces"), d("crises")),
            (Some(12), Some(120), Some(36), None)
        );
        assert!(
            regles_conservation::duree_valide(None) && regles_conservation::duree_valide(Some(0))
        );
        assert!(
            !regles_conservation::duree_valide(Some(-1))
                && !regles_conservation::duree_valide(Some(601))
        );
    }

    #[test]
    fn une_ligne_encore_designee_reste() {
        let (a, b, c) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        // b remplace a, c remplace b ; c n'est pas échue.
        let liens = [(a, b), (b, c)];
        let mut echues: HashSet<Uuid> = [a, b].into_iter().collect();
        regles_conservation::garder_referencees(&mut echues, &liens);
        assert!(echues.is_empty());
        let mut echues: HashSet<Uuid> = [a, b, c].into_iter().collect();
        regles_conservation::garder_referencees(&mut echues, &liens);
        assert_eq!(echues.len(), 3);
    }
}
