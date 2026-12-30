//! Socle 45 (CDI), lot BIB4 : séries de classe (`docs/socles/45_CDI.md` §10.2, CDI-157 à CDI-159, CCD-18, R-CDI22).
//!
//! * une série est un prêt en lot d'une même notice à un **professeur** : un prêt par exemplaire, tous rattachés à la série ;
//! * l'attribution d'un exemplaire à un élève est facultative ; un professeur n'attribue qu'à **ses** élèves (D-022) ;
//! * le retour se fait exemplaire par exemplaire, au scan (le même retour que le comptoir) : il met fin à l'attribution,
//!   et la série se clôt avec son dernier exemplaire ;
//! * un exemplaire manquant reste rattaché au professeur (emprunteur du prêt) et à l'élève attributaire s'il y en a un ;
//!   le professeur peut le réattribuer ;
//! * les prêts d'une série ne comptent pas dans le maximum personnel du professeur ;
//! * un professeur ne voit que **ses** séries ; le comptoir voit toutes les séries (R-CDI22).

use chrono::{DateTime, Utc};
use domain_eleve::{refus_pret, StatutExemplaire};
use ent_auth::{Action, Role};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::cdi::journaliser_exemplaire;
use crate::cdi_pret::{conflit, fait_pret, invalide, regle_effective};
use crate::cdi_reservation::personne_de;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, texte_ligne};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Taille maximale d'une série prêtée d'un coup (une classe, avec de la marge).
pub const SERIE_MAX_EXEMPLAIRES: usize = 200;

#[derive(Debug, Clone, Deserialize)]
pub struct PreterSerie {
    /// Jeton de la carte du professeur.
    pub jeton: String,
    /// Codes-barres des exemplaires remis (tous de la même notice).
    pub codes_barres: Vec<String>,
    pub derogation_motif: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AttribuerExemplaire {
    pub code_barres: String,
    pub eleve_id: Uuid,
}

#[derive(Debug, Clone, Serialize)]
pub struct SerieVue {
    pub id: Uuid,
    pub notice_id: Uuid,
    pub titre: Option<String>,
    pub professeur_nom: String,
    pub ouverte_le: DateTime<Utc>,
    pub close_le: Option<DateTime<Utc>>,
    pub total: i64,
    pub rendus: i64,
    pub a_rendre: i64,
    pub attribues: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ManquantVue {
    pub exemplaire_id: Uuid,
    pub code_barres: String,
    /// Élève attributaire s'il y en a un ; sinon l'exemplaire reste rattaché au professeur seul (CCD-18).
    pub eleve_id: Option<Uuid>,
    pub eleve_nom: Option<String>,
    pub eleve_prenom: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SerieBilan {
    pub serie: SerieVue,
    pub manquants: Vec<ManquantVue>,
}

/// Fin de l'attribution de l'exemplaire rendu et clôture de la série si c'était le dernier. Appelée par le retour,
/// dans sa transaction.
pub(crate) async fn apres_retour(
    c: &mut PgConnection,
    etab: Uuid,
    serie: Uuid,
    exemplaire: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "UPDATE ent_pret_serie_attribution SET au = now(), eleve_id = NULL
          WHERE etablissement_id = $1 AND serie_id = $2 AND exemplaire_id = $3 AND au IS NULL",
    )
    .bind(etab)
    .bind(serie)
    .bind(exemplaire)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    sqlx::query(
        "UPDATE ent_pret_serie s SET close_le = now()
          WHERE s.etablissement_id = $1 AND s.id = $2 AND s.close_le IS NULL
            AND NOT EXISTS (SELECT 1 FROM ent_pret p WHERE p.etablissement_id = s.etablissement_id
                               AND p.serie_pret_id = s.id AND p.etat = 'ouvert')",
    )
    .bind(etab)
    .bind(serie)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}

const SELECT_SERIE: &str = "SELECT s.id, s.notice_id, n.titre, pe.nom AS professeur_nom, s.ouverte_le, s.close_le,
        (SELECT count(*) FROM ent_pret p WHERE p.etablissement_id = s.etablissement_id AND p.serie_pret_id = s.id) AS total,
        (SELECT count(*) FROM ent_pret p WHERE p.etablissement_id = s.etablissement_id AND p.serie_pret_id = s.id AND p.etat = 'rendu') AS rendus,
        (SELECT count(*) FROM ent_pret p WHERE p.etablissement_id = s.etablissement_id AND p.serie_pret_id = s.id AND p.etat = 'ouvert') AS a_rendre,
        (SELECT count(*) FROM ent_pret_serie_attribution a WHERE a.etablissement_id = s.etablissement_id AND a.serie_id = s.id AND a.au IS NULL) AS attribues
   FROM ent_pret_serie s
   JOIN ent_personne pe ON pe.id = s.professeur_personne_id
   LEFT JOIN ent_cdi_notice n ON n.etablissement_id = s.etablissement_id AND n.id = s.notice_id";

fn serie_depuis(r: &sqlx::postgres::PgRow) -> SerieVue {
    SerieVue {
        id: r.get("id"),
        notice_id: r.get("notice_id"),
        titre: r.get("titre"),
        professeur_nom: r.get("professeur_nom"),
        ouverte_le: r.get("ouverte_le"),
        close_le: r.get("close_le"),
        total: r.get("total"),
        rendus: r.get("rendus"),
        a_rendre: r.get("a_rendre"),
        attribues: r.get("attribues"),
    }
}

/// Portée d'un acteur sur les séries : le comptoir voit tout ; un professeur ne voit que les siennes (R-CDI22).
enum PorteeSerie {
    Comptoir,
    Professeur(Uuid),
}

impl PgEnt {
    async fn portee_serie(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<PorteeSerie, EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::CdiPreter)
            .await?
        {
            return Ok(PorteeSerie::Comptoir);
        }
        if Role::parse(role) == Some(Role::Prof)
            && self
                .a_action_etablissement(etab, acteur, role, Action::CdiLire)
                .await?
        {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let moi = personne_de(&mut tx, etab, acteur).await?;
            return Ok(PorteeSerie::Professeur(moi));
        }
        Err(EntDbError::Forbidden)
    }

    /// CDI-157 : prête une série de classe à un professeur, au comptoir. Même notice pour tous les exemplaires, tous
    /// disponibles ; le maximum personnel ne s'applique pas à une série, mais un retard bloque (dérogation possible).
    pub async fn cdi_serie_preter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        p: PreterSerie,
    ) -> Result<SerieVue, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let motif = match p
            .derogation_motif
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            None => None,
            Some(m) if texte_ligne(m, 3, 300) => Some(m.to_string()),
            Some(_) => {
                return Err(invalide(
                    "motif de dérogation : 3 à 300 caractères sur une ligne",
                ))
            }
        };
        let mut codes: Vec<String> = p
            .codes_barres
            .iter()
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty())
            .collect();
        codes.sort();
        codes.dedup();
        if codes.is_empty() || codes.len() > SERIE_MAX_EXEMPLAIRES {
            return Err(invalide("une série compte de 1 à 200 exemplaires"));
        }
        let aujourdhui = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (prof, cat) = Self::carte_active(&mut tx, etab, &p.jeton).await?;
        if cat.code != domain_eleve::CategorieEmprunteur::Personnel.code() {
            return Err(conflit("série de classe : carte de personnel requise"));
        }
        let (_, en_retard) = Self::comptes(&mut tx, etab, prof, aujourdhui).await?;
        let lignes = sqlx::query(
            "SELECT e.id, e.code_barres, e.statut, e.notice_id, n.nature_code, n.titre
               FROM ent_exemplaire e LEFT JOIN ent_cdi_notice n ON n.etablissement_id = e.etablissement_id AND n.id = e.notice_id
              WHERE e.etablissement_id = $1 AND e.code_barres = ANY($2) ORDER BY e.code_barres FOR UPDATE OF e",
        )
        .bind(etab)
        .bind(&codes)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if lignes.len() != codes.len() {
            return Err(introuvable());
        }
        let notice: Option<Uuid> = lignes[0].get("notice_id");
        let notice = notice.ok_or_else(|| {
            invalide("une série se prête sur une notice : exemplaire sans notice")
        })?;
        if lignes
            .iter()
            .any(|l| l.get::<Option<Uuid>, _>("notice_id") != Some(notice))
        {
            return Err(conflit(
                "tous les exemplaires d'une série sont de la même notice",
            ));
        }
        let nature = lignes[0]
            .get::<Option<String>, _>("nature_code")
            .and_then(|n| domain_eleve::NatureNotice::parse(&n));
        let (pretable, duree) =
            regle_effective(&mut tx, etab, cat.id, cat.duree_jours, nature).await?;
        for l in &lignes {
            let statut = StatutExemplaire::parse(&l.get::<String, _>("statut"))
                .ok_or_else(|| invalide("statut inconnu"))?;
            if let Some(m) = refus_pret(
                statut,
                pretable,
                i32::MAX,
                0,
                en_retard as i32,
                motif.is_some(),
            ) {
                return Err(conflit(m));
            }
        }
        let serie = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_pret_serie (id, etablissement_id, notice_id, professeur_personne_id, ouverte_par) VALUES ($1,$2,$3,$4,$5)")
            .bind(serie)
            .bind(etab)
            .bind(notice)
            .bind(prof)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let echeance = crate::cdi_calendrier::echeance_ouverte(
            &mut tx,
            etab,
            domain_eleve::echeance_pret(aujourdhui, duree),
        )
        .await?;
        for l in &lignes {
            let exemplaire: Uuid = l.get("id");
            let pret = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_pret (id, etablissement_id, exemplaire_id, emprunteur_personne_id, categorie_id, echeance, derogation_motif, ouvert_par, origine, serie_pret_id)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,'serie',$9)",
            )
            .bind(pret)
            .bind(etab)
            .bind(exemplaire)
            .bind(prof)
            .bind(cat.id)
            .bind(echeance)
            .bind(&motif)
            .bind(acteur)
            .bind(serie)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query("UPDATE ent_exemplaire SET statut = 'en_pret', version = version + 1, modifie_le = now(), modifie_par = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(exemplaire)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            journaliser_exemplaire(
                &mut tx,
                etab,
                exemplaire,
                "statut",
                Some("disponible"),
                Some("en_pret"),
                acteur,
                None,
            )
            .await?;
            fait_pret(
                &mut tx,
                etab,
                Some(pret),
                exemplaire,
                "ouverture",
                acteur,
                None,
            )
            .await?;
            if let Some(m) = &motif {
                fait_pret(
                    &mut tx,
                    etab,
                    Some(pret),
                    exemplaire,
                    "derogation",
                    acteur,
                    Some(m),
                )
                .await?;
            }
        }
        let vue = sqlx::query(&format!(
            "{SELECT_SERIE} WHERE s.etablissement_id = $1 AND s.id = $2"
        ))
        .bind(etab)
        .bind(serie)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(serie_depuis(&vue))
    }

    /// CDI-279 : confie les exemplaires encore dehors à un autre professeur (sa carte fait foi). La série d'origine est
    /// close, une nouvelle s'ouvre ; les élèves attributaires sont détachés, l'échéance reste.
    pub async fn cdi_serie_transferer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        serie: Uuid,
        jeton: &str,
    ) -> Result<SerieVue, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ligne = sqlx::query("SELECT notice_id, professeur_personne_id FROM ent_pret_serie WHERE etablissement_id = $1 AND id = $2 AND close_le IS NULL FOR UPDATE")
            .bind(etab)
            .bind(serie)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(|| conflit("cette série est déjà rendue"))?;
        let (notice, ancien): (Uuid, Uuid) = (ligne.get(0), ligne.get(1));
        let (prof, cat) = Self::carte_active(&mut tx, etab, jeton).await?;
        if cat.code != domain_eleve::CategorieEmprunteur::Personnel.code() {
            return Err(conflit("série de classe : carte de personnel requise"));
        }
        if prof == ancien {
            return Err(conflit("la série est déjà chez ce professeur"));
        }
        let nouvelle = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_pret_serie (id, etablissement_id, notice_id, professeur_personne_id, ouverte_par) VALUES ($1,$2,$3,$4,$5)")
            .bind(nouvelle)
            .bind(etab)
            .bind(notice)
            .bind(prof)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let prets: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "UPDATE ent_pret SET emprunteur_personne_id = $3, serie_pret_id = $4, version = version + 1, modifie_le = now()
              WHERE etablissement_id = $1 AND serie_pret_id = $2 AND etat = 'ouvert' RETURNING id, exemplaire_id",
        )
        .bind(etab)
        .bind(serie)
        .bind(prof)
        .bind(nouvelle)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (pret, exemplaire) in prets {
            fait_pret(
                &mut tx,
                etab,
                Some(pret),
                exemplaire,
                "ouverture",
                acteur,
                Some("série confiée à un autre professeur"),
            )
            .await?;
        }
        sqlx::query("UPDATE ent_pret_serie_attribution SET au = now(), eleve_id = NULL WHERE etablissement_id = $1 AND serie_id = $2 AND au IS NULL")
            .bind(etab)
            .bind(serie)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query(
            "UPDATE ent_pret_serie SET close_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(serie)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let vue = sqlx::query(&format!(
            "{SELECT_SERIE} WHERE s.etablissement_id = $1 AND s.id = $2"
        ))
        .bind(etab)
        .bind(nouvelle)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(serie_depuis(&vue))
    }

    /// Les séries de l'acteur : toutes pour le comptoir, les siennes pour un professeur ; les ouvertes d'abord.
    pub async fn cdi_series_pretees_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<SerieVue>, EntDbError> {
        let portee = self.portee_serie(etab, acteur, role).await?;
        let prof: Option<Uuid> = match portee {
            PorteeSerie::Comptoir => None,
            PorteeSerie::Professeur(p) => Some(p),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(&format!(
            "{SELECT_SERIE} WHERE s.etablissement_id = $1 AND ($2::uuid IS NULL OR s.professeur_personne_id = $2)
              ORDER BY (s.close_le IS NOT NULL), s.ouverte_le DESC, s.id LIMIT 200"
        ))
        .bind(etab)
        .bind(prof)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.iter().map(serie_depuis).collect())
    }

    /// Charge la série en vérifiant la portée de l'acteur : la série d'un autre professeur est « introuvable » (R-CDI22).
    async fn serie_visible(
        &self,
        tx: &mut PgConnection,
        etab: Uuid,
        portee: &PorteeSerie,
        serie: Uuid,
    ) -> Result<SerieVue, EntDbError> {
        let r = sqlx::query(&format!(
            "{SELECT_SERIE} WHERE s.etablissement_id = $1 AND s.id = $2"
        ))
        .bind(etab)
        .bind(serie)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if let PorteeSerie::Professeur(moi) = portee {
            let prof: Uuid = sqlx::query_scalar("SELECT professeur_personne_id FROM ent_pret_serie WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(serie)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if prof != *moi {
                return Err(introuvable());
            }
        }
        Ok(serie_depuis(&r))
    }

    /// CDI-158 : attribue (ou réattribue) un exemplaire encore prêté à un élève. Un professeur n'attribue qu'aux élèves
    /// de ses cours (D-022) ; le comptoir attribue à tout élève de l'établissement.
    pub async fn cdi_serie_attribuer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        serie: Uuid,
        a: AttribuerExemplaire,
    ) -> Result<SerieVue, EntDbError> {
        let portee = self.portee_serie(etab, acteur, role).await?;
        if matches!(portee, PorteeSerie::Professeur(_)) {
            // Même règle que partout : les élèves que l'acteur peut suivre (None = tous).
            if let Some(ok) = self
                .eleves_autorises(etab, acteur, role, Action::SuiviEleve)
                .await?
            {
                if !ok.contains(&a.eleve_id) {
                    return Err(introuvable());
                }
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.serie_visible(&mut tx, etab, &portee, serie).await?;
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(a.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        // L'exemplaire doit être prêté dans cette série et pas encore rendu.
        let ex: Uuid = sqlx::query_scalar(
            "SELECT p.exemplaire_id FROM ent_pret p JOIN ent_exemplaire e ON e.etablissement_id = p.etablissement_id AND e.id = p.exemplaire_id
              WHERE p.etablissement_id = $1 AND p.serie_pret_id = $2 AND p.etat = 'ouvert' AND e.code_barres = $3 FOR UPDATE OF p",
        )
        .bind(etab)
        .bind(serie)
        .bind(a.code_barres.trim())
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| conflit("cet exemplaire n'est pas prêté dans cette série, ou déjà rendu"))?;
        sqlx::query("UPDATE ent_pret_serie_attribution SET au = now(), eleve_id = NULL WHERE etablissement_id = $1 AND serie_id = $2 AND exemplaire_id = $3 AND au IS NULL")
            .bind(etab)
            .bind(serie)
            .bind(ex)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("INSERT INTO ent_pret_serie_attribution (id, etablissement_id, serie_id, exemplaire_id, eleve_id, attribue_par) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(serie)
            .bind(ex)
            .bind(a.eleve_id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let vue = self.serie_visible(&mut tx, etab, &portee, serie).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    /// CDI-159 : bilan d'une série, avec les exemplaires manquants et, pour chacun, l'élève attributaire.
    pub async fn cdi_serie_bilan_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        serie: Uuid,
    ) -> Result<SerieBilan, EntDbError> {
        let portee = self.portee_serie(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let vue = self.serie_visible(&mut tx, etab, &portee, serie).await?;
        let rows = sqlx::query(
            "SELECT p.exemplaire_id, e.code_barres, a.eleve_id, el.nom, el.prenom
               FROM ent_pret p
               JOIN ent_exemplaire e ON e.etablissement_id = p.etablissement_id AND e.id = p.exemplaire_id
               LEFT JOIN ent_pret_serie_attribution a ON a.etablissement_id = p.etablissement_id AND a.serie_id = p.serie_pret_id
                    AND a.exemplaire_id = p.exemplaire_id AND a.au IS NULL
               LEFT JOIN ent_eleve el ON el.etablissement_id = a.etablissement_id AND el.id = a.eleve_id
              WHERE p.etablissement_id = $1 AND p.serie_pret_id = $2 AND p.etat = 'ouvert'
              ORDER BY e.code_barres",
        )
        .bind(etab)
        .bind(serie)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let manquants = rows
            .iter()
            .map(|r| ManquantVue {
                exemplaire_id: r.get("exemplaire_id"),
                code_barres: r.get("code_barres"),
                eleve_id: r.get("eleve_id"),
                eleve_nom: r.get("nom"),
                eleve_prenom: r.get("prenom"),
            })
            .collect();
        Ok(SerieBilan {
            serie: vue,
            manquants,
        })
    }
}
