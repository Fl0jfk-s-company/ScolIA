//! Socle 35 inclusion, lot IN8a : dispositifs collectifs — ULIS, UPE2A, SEGPA (`35_INCLUSION.md` §9.9 ; INC-230, 233,
//! 234, 235, 236, 238). Migration 6427.
//!
//! - **Dispositif** : la direction ou le référent crée un dispositif collectif (nature `ulis`, `upe2a`, `segpa`), désigne
//!   son coordonnateur (un agent avec compte), le ferme quand plus aucun élève n'y est.
//! - **Appartenance** (INC-230, 234, 238, 236) : le coordonnateur ou la gestion inscrit un élève actif (un seul dispositif de
//!   chaque nature à la fois), puis l'en sort avec un bilan de sortie facultatif (scellé) ; la sortie met fin aux inclusions.
//! - **Inclusions** (INC-235) : l'élève est inclus dans une matière (classe d'accueil) ; une inclusion par matière à la fois.
//! - **Bilan par période** (INC-233) : texte scellé, un par période, ajout seul.
//! - **Positionnement UPE2A** (INC-234) : langue de scolarisation antérieure et niveau (CECRL) par compétence ; **ni
//!   nationalité ni pays d'origine** (R-INC25) ; ajout seul.
//! - **Lectures** : gestion et coordonnateur ; les personnels qui lisent les aménagements de l'élève voient ses inclusions
//!   (professeurs d'accueil) ; la famille voit l'appartenance et les matières d'inclusion, jamais les bilans.
//!
//! ULIS : donnée de santé indirecte (CJUE C-184/20) ; UPE2A : non. Tout est cloisonné par établissement (RLS) ; l'IA ne lit
//! rien de ce lot (R-INC19).

use chrono::NaiveDate;
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::inclusion_in1::{evenement, inc_tracer, inc_tracer_lecture};
use crate::inclusion_in2::eleve_actif;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::sante_s2c::jour_etab;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const COLLECTIF_ENTREE: &str = "inclusion.collectif_entree";
    pub const COLLECTIF_SORTIE: &str = "inclusion.collectif_sortie";
    pub const INCLUSION_PLANIFIEE: &str = "inclusion.inclusion_planifiee";
}

const T_MEMBRE: &str = "ent_inc_collectif_eleve";
const T_BILAN: &str = "ent_inc_inclusion_bilan";
const NATURES: [&str; 3] = ["ulis", "upe2a", "segpa"];
const COMPETENCES: [&str; 4] = [
    "comprehension_orale",
    "expression_orale",
    "comprehension_ecrite",
    "expression_ecrite",
];
const NIVEAUX: [&str; 6] = ["pre_a1", "a1", "a2", "b1", "b2", "c1"];
const LIBELLE_MAX: usize = 120;
const MATIERE_MAX: usize = 80;
const PERIODE_MAX: usize = 40;
const TEXTE_MAX: usize = 4000;
const INCLUSIONS_MAX: i64 = 20;
const MEMBRES_MAX: i64 = 400;
/// Genres de notification de la prévenance (INC-232) ; deux, car la clé d'unicité de `ent_notification` est (événement, personne, genre).
const KIND_ACCUEIL: &str = "inclusion_accueil";
const KIND_ACCUEIL_FIN: &str = "inclusion_accueil_fin";

/// Minuscule et accents repliés : « Mathématiques » et « mathematiques » désignent la même matière.
fn plier(s: &str) -> String {
    crate::copilote::normaliser(s.trim())
}

/// Les utilisateurs à prévenir pour un cours : intervenants (titulaire, co-enseignant, suppléant) à `jour` des services
/// ouverts de la classe et de ses groupes, dont la matière du référentiel porte ce libellé. Dédoublonné par compte ;
/// agents fusionnés, sans compte ou sans appartenance à l'établissement ignorés. Retourne aussi le libellé du service.
async fn professeurs_du_cours(
    conn: &mut PgConnection,
    etab: Uuid,
    classe: Uuid,
    matiere: &str,
    jour: NaiveDate,
) -> Result<(Vec<Uuid>, Option<String>), EntDbError> {
    let l: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT DISTINCT pe.user_id, m.libelle
           FROM ent_service_enseignement s
           JOIN ent_matiere m ON m.id = s.matiere_id AND m.etablissement_id = s.etablissement_id
           JOIN ent_annee_scolaire y ON y.id = s.annee_id AND y.etablissement_id = s.etablissement_id AND y.cloturee_le IS NULL
          CROSS JOIN LATERAL ent_service_intervenants_a(s.etablissement_id, s.id, $3) iv
           JOIN ent_agent ag ON ag.etablissement_id = s.etablissement_id AND ag.id = iv.agent_id AND ag.fusionne_dans_agent_id IS NULL
           JOIN ent_personne pe ON pe.etablissement_id = ag.etablissement_id AND pe.id = ag.personne_id AND pe.user_id IS NOT NULL
           JOIN ent_membership mb ON mb.etablissement_id = s.etablissement_id AND mb.user_id = pe.user_id
          WHERE s.etablissement_id = $1 AND s.etat = 'ouvert'
            AND iv.nature IN ('titulaire', 'co_enseignant', 'suppleant')
            AND (s.classe_id = $2 OR s.groupe_id IN (SELECT g.id FROM ent_groupe g WHERE g.etablissement_id = $1 AND g.classe_id = $2))
          ORDER BY pe.user_id")
        .bind(etab).bind(classe).bind(jour).fetch_all(&mut *conn).await.map_err(db)?;
    let voulu = plier(matiere);
    let mut users: Vec<Uuid> = Vec::new();
    let mut libelle = None;
    for (u, lib) in l {
        if plier(&lib) == voulu {
            if !users.contains(&u) {
                users.push(u);
            }
            libelle.get_or_insert(lib);
        }
    }
    Ok((users, libelle))
}

/// Prévient les professeurs d'un cours (INC-232). Le texte ne contient **ni nom d'élève, ni nature de dispositif, ni la
/// matière saisie librement** (elle peut dire une difficulté) : seuls le libellé du référentiel et la classe y figurent.
/// Canal push seulement ; une erreur d'envoi fait échouer l'opération (fail-closed). Retourne le nombre de personnes prévenues.
async fn prevenir_professeurs(
    conn: &mut PgConnection,
    etab: Uuid,
    inclusion: Uuid,
    classe: Uuid,
    libelle_classe: &str,
    matiere: &str,
    jour: NaiveDate,
    kind: &'static str,
) -> Result<usize, EntDbError> {
    let (users, libelle) = professeurs_du_cours(&mut *conn, etab, classe, matiere, jour).await?;
    let Some(libelle) = libelle else { return Ok(0) };
    let (titre, corps) = if kind == KIND_ACCUEIL {
        ("Nouvel accueil dans votre cours".to_string(),
         format!("Un élève est accueilli dans votre cours de {libelle} ({libelle_classe}). Consultez ses aménagements dans ScolIA."))
    } else {
        (
            "Fin d'un accueil dans votre cours".to_string(),
            format!(
                "L'accueil d'un élève dans votre cours de {libelle} ({libelle_classe}) prend fin."
            ),
        )
    };
    let fin = if kind == KIND_ACCUEIL { "debut" } else { "fin" };
    let mut n = 0;
    for u in users {
        crate::notifications::notifier_personne(
            &mut *conn,
            crate::notifications::EnvoiAPlanifier {
                etablissement_id: etab,
                user_id: u,
                kind,
                titre: &titre,
                corps: &corps,
                eleve_id: None,
                notification_id: None,
                source_type: "systeme",
                source_id: inclusion,
                cle_dedup: format!("inc8:{inclusion}:{fin}"),
                droit_requis: None,
                regroupable: false,
                canaux_voulus: &["push"],
            },
            inclusion,
            chrono::Utc::now(),
        )
        .await?;
        n += 1;
    }
    Ok(n)
}

/// Prévient de la fin des inclusions données (retrait ou sortie du dispositif) ; sans effet pour celles sans classe d'accueil.
async fn prevenir_fin(
    conn: &mut PgConnection,
    etab: Uuid,
    inclusions: &[Uuid],
    jour: NaiveDate,
) -> Result<(), EntDbError> {
    if inclusions.is_empty() {
        return Ok(());
    }
    let l: Vec<(Uuid, Uuid, String, String)> = sqlx::query_as(
        "SELECT i.id, i.classe_accueil_id, c.libelle, i.matiere FROM ent_inc_inclusion i
           JOIN ent_classe c ON c.etablissement_id = i.etablissement_id AND c.id = i.classe_accueil_id
          WHERE i.etablissement_id = $1 AND i.id = ANY($2) AND i.classe_accueil_id IS NOT NULL")
        .bind(etab).bind(inclusions).fetch_all(&mut *conn).await.map_err(db)?;
    for (id, classe, lib_classe, matiere) in l {
        prevenir_professeurs(
            &mut *conn,
            etab,
            id,
            classe,
            &lib_classe,
            &matiere,
            jour,
            KIND_ACCUEIL_FIN,
        )
        .await?;
    }
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauCollectif {
    pub nature: String,
    pub libelle: String,
    pub coordonnateur_agent_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CollectifVue {
    pub id: Uuid,
    pub nature: String,
    pub libelle: String,
    pub coordonnateur_agent_id: Option<Uuid>,
    pub ferme_le: Option<NaiveDate>,
    pub eleves_en_cours: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EntreeCollectif {
    pub eleve_id: Uuid,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct SortieCollectif {
    pub bilan: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InclusionVue {
    pub id: Uuid,
    pub matiere: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MembreVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub inclusions: Vec<InclusionVue>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleInclusion {
    pub matiere: String,
    /// Classe d'accueil (INC-232) : si elle est donnée, les professeurs du cours sont prévenus. Figée à la création.
    #[serde(default)]
    pub classe_accueil_id: Option<Uuid>,
}

/// Résultat d'une planification : l'inclusion et le nombre de professeurs réellement prévenus (0 = personne trouvé).
#[derive(Debug, Clone, Serialize)]
pub struct InclusionPlanifiee {
    pub id: Uuid,
    pub professeurs_prevenus: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauBilan {
    pub periode: String,
    pub texte: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BilanVue {
    pub id: Uuid,
    pub periode: String,
    pub texte: String,
    pub cree_le: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NiveauCompetence {
    pub competence: String,
    pub niveau: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauPositionnement {
    pub le: NaiveDate,
    /// Langue de scolarisation antérieure (code ISO 639, 2 ou 3 lettres) : jamais une nationalité ni un pays.
    pub langue_scolarisation: String,
    pub niveaux: Vec<NiveauCompetence>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PositionnementVue {
    pub le: NaiveDate,
    pub langue_scolarisation: String,
    pub competence: String,
    pub niveau: String,
}

/// Élève d'UPE2A dont la durée d'accueil arrive à échéance (INC-236, lot IN8b).
#[derive(Debug, Clone, Serialize)]
pub struct EcheanceUpe2a {
    pub membre_id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub du: NaiveDate,
    /// Date d'entrée + 12 mois : durée d'accueil usuelle en UPE2A, renouvelable [H] (à confirmer sur le texte officiel).
    pub echeance: NaiveDate,
    /// Négatif quand l'échéance est dépassée.
    pub jours_restants: i64,
}

/// Inclusion d'un élève vue des personnels qui lisent ses aménagements (professeurs d'accueil).
#[derive(Debug, Clone, Serialize)]
pub struct InclusionEleveVue {
    pub nature: String,
    pub matiere: String,
    pub du: NaiveDate,
}

/// Vue de la famille : l'appartenance et les matières d'inclusion, jamais les bilans ni les positionnements.
#[derive(Debug, Clone, Serialize)]
pub struct MonCollectif {
    pub nature: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub matieres: Vec<String>,
}

fn valide_nature(n: &str) -> bool {
    NATURES.contains(&n)
}

impl PgEnt {
    /// Droit sur un dispositif : la gestion (référent, direction), ou son coordonnateur. Renvoie (nature, fermé).
    /// Un personnel sans droit reçoit « introuvable » ; un rôle non personnel, « interdit ».
    async fn in8_collectif(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        gestion_seule: bool,
        ecrire: bool,
    ) -> Result<(String, bool), EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let verrou = if ecrire {
            "FOR NO KEY UPDATE OF c"
        } else {
            "FOR SHARE OF c"
        };
        let (nature, ferme, coord_user): (String, bool, Option<Uuid>) = sqlx::query_as(
            &format!("SELECT c.nature, c.ferme_le IS NOT NULL,
                    (SELECT p.user_id FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
                      WHERE a.etablissement_id = c.etablissement_id AND a.id = c.coordonnateur_agent_id AND a.fusionne_dans_agent_id IS NULL)
               FROM ent_inc_collectif c WHERE c.etablissement_id = $1 AND c.id = $2 {verrou}"))
            .bind(etab).bind(id).fetch_optional(&mut *conn).await.map_err(db)?.ok_or_else(introuvable)?;
        let gestion = match self.in1_gestionnaire(&mut *conn, etab, acteur, role).await {
            Ok(_) => true,
            Err(EntDbError::Forbidden) => false,
            Err(e) => return Err(e),
        };
        if gestion || (!gestion_seule && coord_user == Some(acteur)) {
            Ok((nature, ferme))
        } else {
            Err(introuvable())
        }
    }

    /// Droit sur une appartenance : renvoie (collectif, élève, nature, sortie faite).
    async fn in8_membre(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        membre: Uuid,
        ecrire: bool,
    ) -> Result<(Uuid, Uuid, String, bool), EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let verrou = if ecrire { "FOR UPDATE" } else { "FOR SHARE" };
        let (collectif, eleve, sortie): (Uuid, Uuid, bool) = sqlx::query_as(
            &format!("SELECT collectif_id, eleve_id, au IS NOT NULL FROM ent_inc_collectif_eleve WHERE etablissement_id = $1 AND id = $2 {verrou}"))
            .bind(etab).bind(membre).fetch_optional(&mut *conn).await.map_err(db)?.ok_or_else(introuvable)?;
        let (nature, _) = self
            .in8_collectif(conn, etab, acteur, role, collectif, false, false)
            .await?;
        Ok((collectif, eleve, nature, sortie))
    }

    /// Crée un dispositif collectif.
    pub async fn inclusion_collectif_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouveauCollectif,
    ) -> Result<Uuid, EntDbError> {
        let libelle = n.libelle.trim().to_string();
        if !valide_nature(&n.nature) {
            return Err(refus(
                RefusMetier::Invalide,
                "La nature du dispositif est ULIS, UPE2A ou SEGPA.",
            ));
        }
        if libelle.is_empty() || libelle.chars().count() > LIBELLE_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "Le libellé tient en 120 caractères au plus.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        if let Some(agent) = n.coordonnateur_agent_id {
            agent_avec_compte(&mut tx, etab, agent).await?;
        }
        let id = Uuid::new_v4();
        let ins = sqlx::query("INSERT INTO ent_inc_collectif (id, etablissement_id, nature, libelle, coordonnateur_agent_id, cree_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id).bind(etab).bind(&n.nature).bind(&libelle).bind(n.coordonnateur_agent_id).bind(acteur).execute(&mut *tx).await;
        if let Err(sqlx::Error::Database(e)) = &ins {
            if e.is_unique_violation() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Un dispositif de cette nature porte déjà ce libellé.",
                ));
            }
        }
        ins.map_err(db)?;
        inc_tracer(&mut tx, etab, acteur, role, None, "collectif", "creer").await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Désigne (ou retire) le coordonnateur d'un dispositif ouvert.
    pub async fn inclusion_collectif_coordonnateur_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        agent: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, ferme) = self
            .in8_collectif(&mut tx, etab, acteur, role, id, true, true)
            .await?;
        if ferme {
            return Err(refus(RefusMetier::Conflit, "Ce dispositif est fermé."));
        }
        if let Some(a) = agent {
            agent_avec_compte(&mut tx, etab, a).await?;
        }
        sqlx::query("UPDATE ent_inc_collectif SET coordonnateur_agent_id = $3 WHERE etablissement_id = $1 AND id = $2 AND ferme_le IS NULL")
            .bind(etab).bind(id).bind(agent).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(&mut tx, etab, acteur, role, None, "collectif", "modifier").await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ferme un dispositif : plus aucun élève en cours.
    pub async fn inclusion_collectif_fermer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, ferme) = self
            .in8_collectif(&mut tx, etab, acteur, role, id, true, true)
            .await?;
        if ferme {
            return Err(refus(RefusMetier::Conflit, "Ce dispositif est déjà fermé."));
        }
        let en_cours: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_inc_collectif_eleve WHERE etablissement_id = $1 AND collectif_id = $2 AND au IS NULL")
            .bind(etab).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
        if en_cours > 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "Sortez d'abord les élèves du dispositif.",
            ));
        }
        let jour = jour_etab(&mut tx, etab).await?;
        sqlx::query("UPDATE ent_inc_collectif SET ferme_le = $3 WHERE etablissement_id = $1 AND id = $2 AND ferme_le IS NULL")
            .bind(etab).bind(id).bind(jour).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(&mut tx, etab, acteur, role, None, "collectif", "modifier").await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les dispositifs : tous pour la gestion, les siens pour un coordonnateur.
    pub async fn inclusion_collectifs_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<CollectifVue>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let gestion = match self.in1_gestionnaire(&mut tx, etab, acteur, role).await {
            Ok(_) => true,
            Err(EntDbError::Forbidden) => false,
            Err(e) => return Err(e),
        };
        let l: Vec<(Uuid, String, String, Option<Uuid>, Option<NaiveDate>, i64)> = sqlx::query_as(
            "SELECT c.id, c.nature, c.libelle, c.coordonnateur_agent_id, c.ferme_le,
                    (SELECT count(*) FROM ent_inc_collectif_eleve m WHERE m.etablissement_id = c.etablissement_id AND m.collectif_id = c.id AND m.au IS NULL)
               FROM ent_inc_collectif c
              WHERE c.etablissement_id = $1
                AND ($2 OR EXISTS (SELECT 1 FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
                                    WHERE a.etablissement_id = c.etablissement_id AND a.id = c.coordonnateur_agent_id
                                      AND a.fusionne_dans_agent_id IS NULL AND p.user_id = $3))
              ORDER BY c.ferme_le IS NOT NULL, c.nature, c.libelle LIMIT 100")
            .bind(etab).bind(gestion).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?;
        if gestion || !l.is_empty() {
            inc_tracer(&mut tx, etab, acteur, role, None, "collectif", "lister").await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, nature, libelle, coordonnateur_agent_id, ferme_le, eleves_en_cours)| {
                    CollectifVue {
                        id,
                        nature,
                        libelle,
                        coordonnateur_agent_id,
                        ferme_le,
                        eleves_en_cours,
                    }
                },
            )
            .collect())
    }

    /// Inscrit un élève dans un dispositif (INC-230, 234, 238).
    pub async fn inclusion_collectif_entrer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        e: EntreeCollectif,
    ) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (nature, ferme) = self
            .in8_collectif(&mut tx, etab, acteur, role, id, false, true)
            .await?;
        if ferme {
            return Err(refus(RefusMetier::Conflit, "Ce dispositif est fermé."));
        }
        eleve_actif(&mut tx, etab, e.eleve_id).await?;
        // Deux inscriptions simultanées du même élève dans deux dispositifs de même nature ne passent pas ensemble.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 36))")
            .bind(format!("{etab}:{}", e.eleve_id))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_inc_collectif_eleve m JOIN ent_inc_collectif c ON c.etablissement_id = m.etablissement_id AND c.id = m.collectif_id
                             WHERE m.etablissement_id = $1 AND m.eleve_id = $2 AND m.au IS NULL AND c.nature = $3)")
            .bind(etab).bind(e.eleve_id).bind(&nature).fetch_one(&mut *tx).await.map_err(db)?;
        if deja {
            return Err(refus(
                RefusMetier::Conflit,
                "Cet élève est déjà dans un dispositif de cette nature.",
            ));
        }
        let jour = jour_etab(&mut tx, etab).await?;
        let mid = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_inc_collectif_eleve (id, etablissement_id, collectif_id, eleve_id, du, cree_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(mid).bind(etab).bind(id).bind(e.eleve_id).bind(jour).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(e.eleve_id),
            "collectif",
            "creer",
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            types::COLLECTIF_ENTREE,
            mid,
            Some(e.eleve_id),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(mid)
    }

    /// Sort un élève d'un dispositif (INC-236) : met fin à ses inclusions ; bilan de sortie facultatif, scellé.
    pub async fn inclusion_collectif_sortir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        membre: Uuid,
        s: SortieCollectif,
    ) -> Result<(), EntDbError> {
        let bilan = match s.bilan.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(t) if t.chars().count() <= TEXTE_MAX => Some(t.to_string()),
            Some(_) => {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Le bilan tient en 4000 caractères au plus.",
                ))
            }
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, eleve, _, sortie) = self
            .in8_membre(&mut tx, etab, acteur, role, membre, true)
            .await?;
        if sortie {
            return Err(refus(
                RefusMetier::Conflit,
                "Cet élève a déjà quitté le dispositif.",
            ));
        }
        let jour = jour_etab(&mut tx, etab).await?;
        let scelle = match &bilan {
            Some(t) => Some(
                self.infirmerie_repo()
                    .champs()
                    .sceller(T_MEMBRE, "bilan", membre, t)?,
            ),
            None => None,
        };
        let closes: Vec<(Uuid,)> = sqlx::query_as(
            "UPDATE ent_inc_inclusion SET au = GREATEST($3::date, du) WHERE etablissement_id = $1 AND membre_id = $2 AND au IS NULL RETURNING id")
            .bind(etab).bind(membre).bind(jour).fetch_all(&mut *tx).await.map_err(db)?;
        let closes: Vec<Uuid> = closes.into_iter().map(|c| c.0).collect();
        prevenir_fin(&mut tx, etab, &closes, jour).await?;
        let n = sqlx::query("UPDATE ent_inc_collectif_eleve SET au = GREATEST($3::date, du), bilan = $4 WHERE etablissement_id = $1 AND id = $2 AND au IS NULL")
            .bind(etab).bind(membre).bind(jour).bind(scelle).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "Cet élève a déjà quitté le dispositif.",
            ));
        }
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "collectif",
            "modifier",
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            types::COLLECTIF_SORTIE,
            membre,
            Some(eleve),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les élèves d'un dispositif (en cours, avec leurs inclusions ouvertes) : gestion et coordonnateur.
    pub async fn inclusion_collectif_membres_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<MembreVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in8_collectif(&mut tx, etab, acteur, role, id, false, false)
            .await?;
        let l: Vec<(Uuid, Uuid, String, String, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT m.id, m.eleve_id, e.nom, e.prenom, m.du, m.au
               FROM ent_inc_collectif_eleve m JOIN ent_eleve e ON e.etablissement_id = m.etablissement_id AND e.id = m.eleve_id
              WHERE m.etablissement_id = $1 AND m.collectif_id = $2 AND m.au IS NULL
              ORDER BY e.nom, e.prenom LIMIT $3")
            .bind(etab).bind(id).bind(MEMBRES_MAX).fetch_all(&mut *tx).await.map_err(db)?;
        let mut v = Vec::with_capacity(l.len());
        for (mid, eleve_id, nom, prenom, du, au) in l {
            let incl: Vec<(Uuid, String, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
                "SELECT id, matiere, du, au FROM ent_inc_inclusion WHERE etablissement_id = $1 AND membre_id = $2 AND au IS NULL ORDER BY matiere LIMIT 50")
                .bind(etab).bind(mid).fetch_all(&mut *tx).await.map_err(db)?;
            v.push(MembreVue {
                id: mid,
                eleve_id,
                nom,
                prenom,
                du,
                au,
                inclusions: incl
                    .into_iter()
                    .map(|(id, matiere, du, au)| InclusionVue {
                        id,
                        matiere,
                        du,
                        au,
                    })
                    .collect(),
            });
        }
        inc_tracer(&mut tx, etab, acteur, role, None, "collectif", "lister").await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Alerte à l'échéance de la durée d'accueil en UPE2A (INC-236, lot IN8b) : les élèves encore dans un dispositif
    /// UPE2A dont l'entrée remonte à 12 mois moins `jours` jours ou plus (échéances dépassées comprises). La gestion voit
    /// tous les dispositifs, le coordonnateur les siens ; les élèves que l'acteur ne voit pas (socle 2) sont omis.
    pub async fn inclusion_upe2a_echeances_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jours: i64,
    ) -> Result<Vec<EcheanceUpe2a>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        if !(0..=366).contains(&jours) {
            return Err(refus(
                RefusMetier::Invalide,
                "Le délai d'alerte est de 0 à 366 jours.",
            ));
        }
        let profil = self.profil_champs(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let gestion = match self.in1_gestionnaire(&mut tx, etab, acteur, role).await {
            Ok(_) => true,
            Err(EntDbError::Forbidden) => false,
            Err(e) => return Err(e),
        };
        let jour = jour_etab(&mut tx, etab).await?;
        let l: Vec<(Uuid, Uuid, String, String, NaiveDate, NaiveDate)> = sqlx::query_as(
            "SELECT m.id, m.eleve_id, e.nom, e.prenom, m.du, (m.du + interval '12 months')::date AS echeance
               FROM ent_inc_collectif_eleve m
               JOIN ent_inc_collectif c ON c.etablissement_id = m.etablissement_id AND c.id = m.collectif_id
               JOIN ent_eleve e ON e.etablissement_id = m.etablissement_id AND e.id = m.eleve_id
              WHERE m.etablissement_id = $1 AND c.nature = 'upe2a' AND m.au IS NULL
                AND (m.du + interval '12 months')::date <= $2::date + $3::int
                AND ($4 OR EXISTS (SELECT 1 FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
                                    WHERE a.etablissement_id = c.etablissement_id AND a.id = c.coordonnateur_agent_id
                                      AND a.fusionne_dans_agent_id IS NULL AND p.user_id = $5))
              ORDER BY echeance, e.nom, e.prenom LIMIT $6")
            .bind(etab).bind(jour).bind(jours as i32).bind(gestion).bind(acteur).bind(MEMBRES_MAX)
            .fetch_all(&mut *tx).await.map_err(db)?;
        let ids: Vec<Uuid> = l.iter().map(|r| r.1).collect();
        let caches = self
            .proteges_caches_conn(&mut tx, etab, role, &profil, &ids)
            .await?;
        inc_tracer(&mut tx, etab, acteur, role, None, "collectif", "lister").await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .filter(|r| !caches.contains(&r.1))
            .map(
                |(membre_id, eleve_id, nom, prenom, du, echeance)| EcheanceUpe2a {
                    membre_id,
                    eleve_id,
                    nom,
                    prenom,
                    du,
                    echeance,
                    jours_restants: (echeance - jour).num_days(),
                },
            )
            .collect())
    }

    /// Planifie l'inclusion de l'élève dans une matière (INC-235).
    pub async fn inclusion_inclusion_planifier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        membre: Uuid,
        n: NouvelleInclusion,
    ) -> Result<Uuid, EntDbError> {
        self.inclusion_inclusion_planifier_prevenir_for_actor(etab, acteur, role, membre, n)
            .await
            .map(|p| p.id)
    }

    /// Comme [`Self::inclusion_inclusion_planifier_for_actor`], avec la prévenance des professeurs d'accueil (INC-232).
    pub async fn inclusion_inclusion_planifier_prevenir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        membre: Uuid,
        n: NouvelleInclusion,
    ) -> Result<InclusionPlanifiee, EntDbError> {
        let matiere = n.matiere.trim().to_string();
        if matiere.is_empty() || matiere.chars().count() > MATIERE_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "La matière tient en 80 caractères au plus.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, eleve, _, sortie) = self
            .in8_membre(&mut tx, etab, acteur, role, membre, true)
            .await?;
        if sortie {
            return Err(refus(
                RefusMetier::Conflit,
                "Cet élève a quitté le dispositif.",
            ));
        }
        eleve_actif(&mut tx, etab, eleve).await?;
        let classe = match n.classe_accueil_id {
            None => None,
            Some(c) => {
                let ok: Option<(String,)> = sqlx::query_as(
                    "SELECT c.libelle FROM ent_classe c JOIN ent_annee_scolaire y ON y.id = c.annee_id AND y.etablissement_id = c.etablissement_id
                      WHERE c.etablissement_id = $1 AND c.id = $2 AND y.cloturee_le IS NULL")
                    .bind(etab).bind(c).fetch_optional(&mut *tx).await.map_err(db)?;
                match ok {
                    Some((l,)) => Some((c, l)),
                    None => {
                        return Err(refus(
                            RefusMetier::Invalide,
                            "Classe d'accueil inconnue ou d'une année clôturée.",
                        ))
                    }
                }
            }
        };
        let nb: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_inc_inclusion WHERE etablissement_id = $1 AND membre_id = $2 AND au IS NULL")
            .bind(etab).bind(membre).fetch_one(&mut *tx).await.map_err(db)?;
        if nb >= INCLUSIONS_MAX {
            return Err(refus(
                RefusMetier::Conflit,
                "Vingt inclusions en cours au plus par élève.",
            ));
        }
        let jour = jour_etab(&mut tx, etab).await?;
        let iid = Uuid::new_v4();
        let ins = sqlx::query("INSERT INTO ent_inc_inclusion (id, etablissement_id, membre_id, matiere, du, cree_par, classe_accueil_id) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(iid).bind(etab).bind(membre).bind(&matiere).bind(jour).bind(acteur).bind(classe.as_ref().map(|c| c.0)).execute(&mut *tx).await;
        if let Err(sqlx::Error::Database(e)) = &ins {
            if e.is_unique_violation() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Cet élève est déjà inclus dans cette matière.",
                ));
            }
        }
        ins.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "collectif",
            "modifier",
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            types::INCLUSION_PLANIFIEE,
            iid,
            Some(eleve),
            acteur,
        )
        .await?;
        let mut prevenus = 0;
        if let Some((cid, libelle_classe)) = &classe {
            prevenus = prevenir_professeurs(
                &mut tx,
                etab,
                iid,
                *cid,
                libelle_classe,
                &matiere,
                jour,
                KIND_ACCUEIL,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(InclusionPlanifiee {
            id: iid,
            professeurs_prevenus: prevenus,
        })
    }

    /// Met fin à une inclusion, une fois.
    pub async fn inclusion_inclusion_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let membre: Uuid = sqlx::query_scalar(
            "SELECT membre_id FROM ent_inc_inclusion WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| {
            if Role::parse(role).is_some_and(|r| r.is_staff()) {
                introuvable()
            } else {
                EntDbError::Forbidden
            }
        })?;
        let (_, eleve, _, _) = self
            .in8_membre(&mut tx, etab, acteur, role, membre, true)
            .await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let n = sqlx::query("UPDATE ent_inc_inclusion SET au = GREATEST($3::date, du) WHERE etablissement_id = $1 AND id = $2 AND au IS NULL")
            .bind(etab).bind(id).bind(jour).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette inclusion est déjà terminée.",
            ));
        }
        prevenir_fin(&mut tx, etab, &[id], jour).await?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "collectif",
            "modifier",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les inclusions en cours d'un élève, pour les personnels qui lisent ses aménagements (professeurs d'accueil) et la gestion.
    pub async fn inclusion_inclusions_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<InclusionEleveVue>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let gestion = match self.in1_gestionnaire(&mut tx, etab, acteur, role).await {
            Ok(_) => true,
            Err(EntDbError::Forbidden) => false,
            Err(e) => return Err(e),
        };
        if !gestion {
            match self.in3_personnel(etab, acteur, role, eleve).await {
                Ok(()) => {}
                Err(EntDbError::Forbidden) => return Err(introuvable()),
                Err(e) => return Err(e),
            }
        }
        let l: Vec<(String, String, NaiveDate)> = sqlx::query_as(
            "SELECT c.nature, i.matiere, i.du
               FROM ent_inc_inclusion i
               JOIN ent_inc_collectif_eleve m ON m.etablissement_id = i.etablissement_id AND m.id = i.membre_id
               JOIN ent_inc_collectif c ON c.etablissement_id = m.etablissement_id AND c.id = m.collectif_id
              WHERE i.etablissement_id = $1 AND m.eleve_id = $2 AND i.au IS NULL
              ORDER BY i.matiere LIMIT 50")
            .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        inc_tracer_lecture(&mut tx, etab, acteur, role, eleve, "dossier").await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(nature, matiere, du)| InclusionEleveVue {
                nature,
                matiere,
                du,
            })
            .collect())
    }

    /// Ajoute le bilan d'une période (INC-233) : texte scellé, un par période, ajout seul.
    pub async fn inclusion_bilan_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        membre: Uuid,
        n: NouveauBilan,
    ) -> Result<Uuid, EntDbError> {
        let periode = n.periode.trim().to_string();
        let texte = n.texte.trim().to_string();
        if periode.is_empty() || periode.chars().count() > PERIODE_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "La période tient en 40 caractères au plus.",
            ));
        }
        if texte.is_empty() || texte.chars().count() > TEXTE_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "Le bilan tient en 4000 caractères au plus.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, eleve, _, sortie) = self
            .in8_membre(&mut tx, etab, acteur, role, membre, true)
            .await?;
        if sortie {
            return Err(refus(
                RefusMetier::Conflit,
                "Cet élève a quitté le dispositif.",
            ));
        }
        let bid = Uuid::new_v4();
        let scelle = self
            .infirmerie_repo()
            .champs()
            .sceller(T_BILAN, "texte", bid, &texte)?;
        let ins = sqlx::query("INSERT INTO ent_inc_inclusion_bilan (id, etablissement_id, membre_id, periode, texte, cree_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(bid).bind(etab).bind(membre).bind(&periode).bind(scelle).bind(acteur).execute(&mut *tx).await;
        if let Err(sqlx::Error::Database(e)) = &ins {
            if e.is_unique_violation() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Le bilan de cette période est déjà rédigé.",
                ));
            }
        }
        ins.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "collectif",
            "creer",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(bid)
    }

    /// Les bilans d'un élève dans un dispositif : gestion et coordonnateur.
    pub async fn inclusion_bilans_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        membre: Uuid,
    ) -> Result<Vec<BilanVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, eleve, _, _) = self
            .in8_membre(&mut tx, etab, acteur, role, membre, false)
            .await?;
        let l: Vec<(Uuid, String, String, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
            "SELECT id, periode, texte, cree_le FROM ent_inc_inclusion_bilan WHERE etablissement_id = $1 AND membre_id = $2 ORDER BY cree_le DESC LIMIT 50")
            .bind(etab).bind(membre).fetch_all(&mut *tx).await.map_err(db)?;
        let sortie: Option<(String, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
            "SELECT bilan, au::timestamptz FROM ent_inc_collectif_eleve WHERE etablissement_id = $1 AND id = $2 AND bilan IS NOT NULL")
            .bind(etab).bind(membre).fetch_optional(&mut *tx).await.map_err(db)?;
        inc_tracer_lecture(&mut tx, etab, acteur, role, eleve, "dossier").await?;
        tx.commit().await.map_err(db)?;
        let champs = self.infirmerie_repo().champs();
        let mut v = Vec::with_capacity(l.len() + 1);
        if let Some((stocke, le)) = sortie {
            v.push(BilanVue {
                id: membre,
                periode: "Sortie".into(),
                texte: champs.ouvrir(T_MEMBRE, "bilan", membre, &stocke)?,
                cree_le: le,
            });
        }
        for (id, periode, stocke, cree_le) in l {
            v.push(BilanVue {
                id,
                periode,
                texte: champs.ouvrir(T_BILAN, "texte", id, &stocke)?,
                cree_le,
            });
        }
        Ok(v)
    }

    /// Enregistre un positionnement UPE2A (INC-234) : langue de scolarisation antérieure et niveau par compétence.
    pub async fn inclusion_positionnement_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        membre: Uuid,
        p: NouveauPositionnement,
    ) -> Result<(), EntDbError> {
        let langue = p.langue_scolarisation.trim().to_lowercase();
        if !(2..=3).contains(&langue.len()) || !langue.chars().all(|c| c.is_ascii_lowercase()) {
            return Err(refus(
                RefusMetier::Invalide,
                "Indiquez la langue de scolarisation antérieure par son code (fr, ar, uk…).",
            ));
        }
        if p.niveaux.is_empty() || p.niveaux.len() > COMPETENCES.len() {
            return Err(refus(
                RefusMetier::Invalide,
                "Indiquez de une à quatre compétences.",
            ));
        }
        let mut vues: Vec<&str> = Vec::new();
        for n in &p.niveaux {
            if !COMPETENCES.contains(&n.competence.as_str())
                || !NIVEAUX.contains(&n.niveau.as_str())
            {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Compétence ou niveau inconnu.",
                ));
            }
            if vues.contains(&n.competence.as_str()) {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Une compétence ne figure qu'une fois.",
                ));
            }
            vues.push(n.competence.as_str());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, eleve, nature, sortie) = self
            .in8_membre(&mut tx, etab, acteur, role, membre, true)
            .await?;
        if nature != "upe2a" {
            return Err(refus(
                RefusMetier::Invalide,
                "Le positionnement concerne les élèves d'un dispositif UPE2A.",
            ));
        }
        if sortie {
            return Err(refus(
                RefusMetier::Conflit,
                "Cet élève a quitté le dispositif.",
            ));
        }
        let jour = jour_etab(&mut tx, etab).await?;
        if p.le > jour {
            return Err(refus(
                RefusMetier::Invalide,
                "Le positionnement ne peut pas être daté du futur.",
            ));
        }
        for n in &p.niveaux {
            let ins = sqlx::query("INSERT INTO ent_inc_positionnement (id, etablissement_id, membre_id, le, langue_scolarisation, competence, niveau, cree_par)
                                   VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
                .bind(Uuid::new_v4()).bind(etab).bind(membre).bind(p.le).bind(&langue).bind(&n.competence).bind(&n.niveau).bind(acteur)
                .execute(&mut *tx).await;
            if let Err(sqlx::Error::Database(e)) = &ins {
                if e.is_unique_violation() {
                    return Err(refus(
                        RefusMetier::Conflit,
                        "Cette compétence a déjà été positionnée ce jour-là.",
                    ));
                }
            }
            ins.map_err(db)?;
        }
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "collectif",
            "creer",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les positionnements d'un élève d'UPE2A : gestion et coordonnateur.
    pub async fn inclusion_positionnements_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        membre: Uuid,
    ) -> Result<Vec<PositionnementVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, eleve, _, _) = self
            .in8_membre(&mut tx, etab, acteur, role, membre, false)
            .await?;
        let l: Vec<(NaiveDate, String, String, String)> = sqlx::query_as(
            "SELECT le, langue_scolarisation, competence, niveau FROM ent_inc_positionnement
              WHERE etablissement_id = $1 AND membre_id = $2 ORDER BY le DESC, competence LIMIT 100")
            .bind(etab).bind(membre).fetch_all(&mut *tx).await.map_err(db)?;
        inc_tracer_lecture(&mut tx, etab, acteur, role, eleve, "dossier").await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(le, langue_scolarisation, competence, niveau)| PositionnementVue {
                    le,
                    langue_scolarisation,
                    competence,
                    niveau,
                },
            )
            .collect())
    }

    /// Le dispositif de l'élève vu de la famille (titulaire d'un élève mineur) ou de l'élève.
    pub async fn inclusion_mon_collectif_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<MonCollectif>, EntDbError> {
        self.in3_famille(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT m.id, c.nature, m.du, m.au FROM ent_inc_collectif_eleve m
               JOIN ent_inc_collectif c ON c.etablissement_id = m.etablissement_id AND c.id = m.collectif_id
              WHERE m.etablissement_id = $1 AND m.eleve_id = $2 ORDER BY m.du DESC, m.cree_le DESC LIMIT 20")
            .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        let mut v = Vec::with_capacity(l.len());
        for (mid, nature, du, au) in l {
            let matieres: Vec<String> = sqlx::query_scalar(
                "SELECT matiere FROM ent_inc_inclusion WHERE etablissement_id = $1 AND membre_id = $2 AND au IS NULL ORDER BY matiere LIMIT 50")
                .bind(etab).bind(mid).fetch_all(&mut *tx).await.map_err(db)?;
            v.push(MonCollectif {
                nature,
                du,
                au,
                matieres,
            });
        }
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "collectif",
            "lire",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }
}

/// Un agent avec compte (le coordonnateur agit dans l'application).
async fn agent_avec_compte(
    conn: &mut PgConnection,
    etab: Uuid,
    agent: Uuid,
) -> Result<(), EntDbError> {
    let ok: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
                         WHERE a.etablissement_id = $1 AND a.id = $2 AND a.fusionne_dans_agent_id IS NULL AND p.user_id IS NOT NULL)")
        .bind(etab).bind(agent).fetch_one(conn).await.map_err(db)?;
    if ok {
        Ok(())
    } else {
        Err(refus(
            RefusMetier::Invalide,
            "Le coordonnateur doit être un agent avec un compte.",
        ))
    }
}
