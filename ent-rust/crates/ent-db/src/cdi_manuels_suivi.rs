//! Socle 45 (CDI), lot BIB8 (suite) : kits préparés, campagnes datées, échanges au changement de classe ou d'option, accusé
//! de réception. L'accusé est le seul envoi, et il n'a lieu qu'au geste d'une personne.

use chrono::NaiveDate;
use domain_eleve::StatutExemplaire;
use ent_auth::Action;
use ent_types::cdi_manuels::*;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::cdi::journaliser_exemplaire;
use crate::cdi_avis_envois::responsables_tx;
use crate::cdi_manuels::CONCERNE;
use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

fn conflit(m: &'static str) -> EntDbError {
    refus(RefusMetier::Conflit, m)
}

/// Retire des lignes de kit et remet leurs exemplaires en rayon.
async fn liberer_exemplaires_tx(
    c: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    exemplaires: &[Uuid],
) -> Result<(), EntDbError> {
    for x in exemplaires {
        let n = sqlx::query(
            "UPDATE ent_exemplaire SET statut = 'disponible', version = version + 1, modifie_le = now(), modifie_par = $3
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'exclu_pret'
                AND NOT EXISTS (SELECT 1 FROM ent_manuel_remise r WHERE r.etablissement_id = $1 AND r.exemplaire_id = $2 AND r.rendu_le IS NULL)",
        )
        .bind(etab)
        .bind(x)
        .bind(acteur)
        .execute(&mut *c)
        .await
        .map_err(db)?
        .rows_affected();
        if n > 0 {
            journaliser_exemplaire(
                c,
                etab,
                *x,
                "statut",
                Some(StatutExemplaire::ExcluPret.code()),
                Some(StatutExemplaire::Disponible.code()),
                acteur,
                Some("kit de manuels défait"),
            )
            .await?;
        }
    }
    Ok(())
}

/// Avant une remise : la ligne de kit de ce titre pour cet élève disparaît, ainsi que toute réservation de l'exemplaire remis.
pub(crate) async fn oublier_kit_tx(
    c: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    titre: Uuid,
    eleve: Uuid,
    remis: Uuid,
) -> Result<(), EntDbError> {
    let retires: Vec<Uuid> = sqlx::query_scalar(
        "DELETE FROM ent_manuel_kit WHERE etablissement_id = $1 AND ((titre_id = $2 AND eleve_id = $3) OR exemplaire_id = $4) RETURNING exemplaire_id",
    )
    .bind(etab)
    .bind(titre)
    .bind(eleve)
    .bind(remis)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let autres: Vec<Uuid> = retires.into_iter().filter(|x| *x != remis).collect();
    liberer_exemplaires_tx(c, etab, acteur, &autres).await
}

/// Défait les kits d'élèves qui ne sont plus concernés (départ, changement de classe ou d'option, titre retiré).
async fn liberer_kits_perimes_tx(
    c: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    let perimes: Vec<Uuid> = sqlx::query_scalar(&format!(
        "DELETE FROM ent_manuel_kit k WHERE k.etablissement_id = $1 AND NOT EXISTS (
            SELECT 1 FROM ent_manuel_titre t JOIN ent_classe c ON c.etablissement_id = $1 JOIN ent_affectation a ON {CONCERNE}
             WHERE t.etablissement_id = $1 AND t.id = k.titre_id AND t.retire_le IS NULL AND a.eleve_id = k.eleve_id)
         RETURNING k.exemplaire_id"
    ))
    .bind(etab)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    liberer_exemplaires_tx(c, etab, acteur, &perimes).await
}

fn accuse_depuis(r: &sqlx::postgres::PgRow) -> AccuseManuelsDto {
    AccuseManuelsDto {
        id: r.get("id"),
        eleve: r.get("eleve"),
        liste: r.get("liste"),
        demande_le: r.get("demande_le"),
        accuse_le: r.get("accuse_le"),
    }
}

const ACCUSE_SELECT: &str = "SELECT ac.id, trim(concat_ws(' ', el.prenom, el.nom)) AS eleve, ac.liste, ac.cree_le::date AS demande_le, ac.accuse_le::date AS accuse_le
    FROM ent_manuel_accuse ac JOIN ent_eleve el ON el.etablissement_id = ac.etablissement_id AND el.id = ac.eleve_id";

async fn manuels_de_tx(
    c: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<ManuelsEleveDto, EntDbError> {
    let manuels = sqlx::query(
        "SELECT n.titre, x.code_barres FROM ent_manuel_remise r
           JOIN ent_manuel_titre t ON t.etablissement_id = $1 AND t.id = r.titre_id
           JOIN ent_cdi_notice n ON n.etablissement_id = $1 AND n.id = t.notice_id
           JOIN ent_exemplaire x ON x.etablissement_id = $1 AND x.id = r.exemplaire_id
          WHERE r.etablissement_id = $1 AND r.eleve_id = $2 AND r.rendu_le IS NULL ORDER BY n.titre",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?
    .iter()
    .map(|r| ManuelCodeDto { titre: r.get(0), code_barres: r.get(1) })
    .collect();
    let accuse = sqlx::query(&format!("{ACCUSE_SELECT} WHERE ac.etablissement_id = $1 AND ac.eleve_id = $2 ORDER BY ac.cree_le DESC LIMIT 1"))
        .bind(etab)
        .bind(eleve)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .map(|r| accuse_depuis(&r));
    Ok(ManuelsEleveDto { manuels, accuse })
}

/// Titulaire de l'autorité parentale d'un élève encore mineur (R-CDI19 : un majeur est seul concerné).
async fn parent_de_mineur(
    ent: &PgEnt,
    etab: Uuid,
    user: Uuid,
    eleve: Uuid,
) -> Result<bool, EntDbError> {
    if !ent.est_titulaire_autorise(etab, user, eleve).await? {
        return Ok(false);
    }
    let mut tx = TenantTx::begin(ent.pool(), etab).await.map_err(db)?;
    let majeur: Option<bool> = sqlx::query_scalar(
        "SELECT COALESCE(ent_eleve_est_majeur(date_naissance, date_naissance_precision, date_naissance_statut, ent_aujourdhui_etab($1)), false)
           FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(majeur == Some(false))
}

async fn compte_est_eleve_tx(
    c: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    eleve: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3)")
        .bind(etab)
        .bind(user)
        .bind(eleve)
        .fetch_one(c)
        .await
        .map_err(db)
}

impl PgEnt {
    /// CDI-184 : réserve un exemplaire à chaque élève de la classe pour chaque manuel qu'il n'a pas encore.
    pub async fn cdi_manuel_kits_preparer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe: Uuid,
    ) -> Result<KitsPreparesDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let classe_ici: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_classe WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(classe)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !classe_ici {
            return Err(introuvable());
        }
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
            .bind(format!("cdi-kits-{etab}"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        liberer_kits_perimes_tx(&mut tx, etab, acteur).await?;
        let besoins: Vec<(Uuid, Uuid, Uuid)> = sqlx::query_as(&format!(
            "SELECT a.eleve_id, t.id, t.notice_id FROM ent_classe c
               JOIN ent_manuel_titre t ON t.etablissement_id = $1 AND t.retire_le IS NULL
               JOIN ent_affectation a ON {CONCERNE}
               JOIN ent_eleve el ON el.etablissement_id = $1 AND el.id = a.eleve_id
              WHERE c.id = $2
                AND NOT EXISTS (SELECT 1 FROM ent_manuel_remise r WHERE r.etablissement_id = $1 AND r.titre_id = t.id AND r.eleve_id = a.eleve_id AND r.rendu_le IS NULL)
                AND NOT EXISTS (SELECT 1 FROM ent_manuel_kit k WHERE k.etablissement_id = $1 AND k.titre_id = t.id AND k.eleve_id = a.eleve_id)
              ORDER BY el.nom, el.prenom, a.eleve_id, t.id"
        ))
        .bind(etab)
        .bind(classe)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut r = KitsPreparesDto {
            prepares: 0,
            manquants: 0,
        };
        for (eleve, titre, notice) in besoins {
            let exemplaire: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM ent_exemplaire WHERE etablissement_id = $1 AND notice_id = $2 AND statut = 'disponible' AND etat <> 'hors_service'
                  ORDER BY code_barres LIMIT 1 FOR UPDATE SKIP LOCKED",
            )
            .bind(etab)
            .bind(notice)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let Some(x) = exemplaire else {
                r.manquants += 1;
                continue;
            };
            sqlx::query("INSERT INTO ent_manuel_kit (id, etablissement_id, titre_id, exemplaire_id, eleve_id, cree_par) VALUES ($1,$2,$3,$4,$5,$6)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(titre)
                .bind(x)
                .bind(eleve)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            sqlx::query("UPDATE ent_exemplaire SET statut = 'exclu_pret', version = version + 1, modifie_le = now(), modifie_par = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(x)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            journaliser_exemplaire(
                &mut tx,
                etab,
                x,
                "statut",
                Some(StatutExemplaire::Disponible.code()),
                Some(StatutExemplaire::ExcluPret.code()),
                acteur,
                Some("kit de manuels"),
            )
            .await?;
            r.prepares += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Défait les kits préparés pour les élèves d'une classe.
    pub async fn cdi_manuel_kits_annuler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe: Uuid,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let classe_ici: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_classe WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(classe)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !classe_ici {
            return Err(introuvable());
        }
        liberer_kits_perimes_tx(&mut tx, etab, acteur).await?;
        let retires: Vec<Uuid> = sqlx::query_scalar(
            "DELETE FROM ent_manuel_kit k WHERE k.etablissement_id = $1 AND EXISTS (SELECT 1 FROM ent_affectation a
                WHERE a.etablissement_id = $1 AND a.eleve_id = k.eleve_id AND a.classe_id = $2
                  AND a.date_debut <= ent_aujourdhui_etab($1) AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1)))
             RETURNING k.exemplaire_id",
        )
        .bind(etab)
        .bind(classe)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        liberer_exemplaires_tx(&mut tx, etab, acteur, &retires).await?;
        tx.commit().await.map_err(db)
    }

    /// CDI-186 : le kit d'un élève est remis d'un geste. Rend le nombre de manuels remis.
    pub async fn cdi_manuel_kit_remettre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<i64, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        liberer_kits_perimes_tx(&mut tx, etab, acteur).await?;
        let lignes: Vec<(Uuid, Uuid, String, String)> = sqlx::query_as(
            "SELECT k.titre_id, k.exemplaire_id, x.etat, x.statut FROM ent_manuel_kit k
               JOIN ent_exemplaire x ON x.etablissement_id = $1 AND x.id = k.exemplaire_id
              WHERE k.etablissement_id = $1 AND k.eleve_id = $2 FOR UPDATE OF k, x",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if lignes.is_empty() {
            return Err(conflit("aucun kit préparé pour cet élève"));
        }
        let mut n = 0;
        for (titre, exemplaire, etat, statut) in lignes {
            // Exemplaire sorti du kit entre-temps (statut changé à la main) : on ne le remet pas.
            if statut == StatutExemplaire::ExcluPret.code() && etat != "hors_service" {
                sqlx::query("INSERT INTO ent_manuel_remise (id, etablissement_id, titre_id, exemplaire_id, eleve_id, etat_remise, remis_par) VALUES ($1,$2,$3,$4,$5,$6,$7)")
                    .bind(Uuid::new_v4())
                    .bind(etab)
                    .bind(titre)
                    .bind(exemplaire)
                    .bind(eleve)
                    .bind(&etat)
                    .bind(acteur)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                n += 1;
            }
        }
        sqlx::query("DELETE FROM ent_manuel_kit WHERE etablissement_id = $1 AND eleve_id = $2")
            .bind(etab)
            .bind(eleve)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// CDI-189 : élèves qui ont à la fois un manuel à rendre et un manuel à recevoir (changement de classe, groupe, option).
    pub async fn cdi_manuel_echanges_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<EchangeManuelDto>, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a_rendre = sqlx::query(&format!(
            "SELECT r.eleve_id, trim(concat_ws(' ', el.prenom, el.nom)), n.titre, x.code_barres FROM ent_manuel_remise r
               JOIN ent_manuel_titre tr ON tr.etablissement_id = $1 AND tr.id = r.titre_id
               JOIN ent_cdi_notice n ON n.etablissement_id = $1 AND n.id = tr.notice_id
               JOIN ent_exemplaire x ON x.etablissement_id = $1 AND x.id = r.exemplaire_id
               JOIN ent_eleve el ON el.etablissement_id = $1 AND el.id = r.eleve_id
              WHERE r.etablissement_id = $1 AND r.rendu_le IS NULL AND NOT EXISTS (
                    SELECT 1 FROM ent_manuel_titre t JOIN ent_classe c ON c.etablissement_id = $1 JOIN ent_affectation a ON {CONCERNE}
                     WHERE t.etablissement_id = $1 AND t.id = r.titre_id AND t.retire_le IS NULL AND a.eleve_id = r.eleve_id)
              ORDER BY el.nom, el.prenom, r.eleve_id, n.titre LIMIT 500"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out: Vec<EchangeManuelDto> = Vec::new();
        for r in &a_rendre {
            let eleve_id: Uuid = r.get(0);
            if out.last().is_none_or(|e| e.eleve_id != eleve_id) {
                out.push(EchangeManuelDto {
                    eleve_id,
                    eleve: r.get(1),
                    a_rendre: Vec::new(),
                    a_remettre: Vec::new(),
                });
            }
            if let Some(e) = out.last_mut() {
                e.a_rendre.push(ManuelCodeDto {
                    titre: r.get(2),
                    code_barres: r.get(3),
                });
            }
        }
        for e in &mut out {
            e.a_remettre = sqlx::query_scalar(&format!(
                "SELECT n.titre FROM ent_manuel_titre t
                   JOIN ent_cdi_notice n ON n.etablissement_id = $1 AND n.id = t.notice_id
                   JOIN ent_classe c ON c.etablissement_id = $1
                   JOIN ent_affectation a ON {CONCERNE}
                  WHERE t.etablissement_id = $1 AND t.retire_le IS NULL AND a.eleve_id = $2
                    AND NOT EXISTS (SELECT 1 FROM ent_manuel_remise r WHERE r.etablissement_id = $1 AND r.titre_id = t.id AND r.eleve_id = $2 AND r.rendu_le IS NULL)
                  ORDER BY n.titre"
            ))
            .bind(etab)
            .bind(e.eleve_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        // Sans rien à recevoir, c'est un simple retour (départ, titre retiré) : il est déjà dans les dossiers à traiter.
        out.retain(|e| !e.a_remettre.is_empty());
        Ok(out)
    }

    pub async fn cdi_manuel_campagnes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<CampagneManuelsDto>, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let campagnes = sqlx::query(
            "SELECT id, sorte, libelle, close_le IS NOT NULL FROM ent_manuel_campagne WHERE etablissement_id = $1
              ORDER BY close_le IS NOT NULL, cree_le DESC LIMIT 20",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let distribution = format!(
            "SELECT count(*) FROM ent_classe c
               JOIN ent_manuel_titre t ON t.etablissement_id = $1 AND t.retire_le IS NULL
               JOIN ent_affectation a ON {CONCERNE}
              WHERE c.id = $2 AND NOT EXISTS (SELECT 1 FROM ent_manuel_remise r
                    WHERE r.etablissement_id = $1 AND r.titre_id = t.id AND r.eleve_id = a.eleve_id AND r.rendu_le IS NULL)"
        );
        let retour = "SELECT count(*) FROM ent_manuel_remise r WHERE r.etablissement_id = $1 AND r.rendu_le IS NULL AND EXISTS (
                SELECT 1 FROM ent_affectation a WHERE a.etablissement_id = $1 AND a.eleve_id = r.eleve_id AND a.classe_id = $2
                   AND a.date_debut <= ent_aujourdhui_etab($1) AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1)))";
        let mut out = Vec::new();
        for k in &campagnes {
            let (id, sorte, libelle, close): (Uuid, String, String, bool) =
                (k.get(0), k.get(1), k.get(2), k.get(3));
            let lignes = sqlx::query(
                "SELECT p.classe_id, COALESCE(c.libelle, ''), p.jour, p.heure, p.lieu FROM ent_manuel_passage p
                   LEFT JOIN ent_classe c ON c.etablissement_id = $1 AND c.id = p.classe_id
                  WHERE p.etablissement_id = $1 AND p.campagne_id = $2 ORDER BY p.jour, p.heure, c.libelle",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let mut passages = Vec::new();
            for p in &lignes {
                let requete = if sorte == "retour" {
                    retour
                } else {
                    distribution.as_str()
                };
                let restants: i64 = sqlx::query_scalar(requete)
                    .bind(etab)
                    .bind(p.get::<Uuid, _>(0))
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(db)?;
                passages.push(PassageManuelsDto {
                    classe: p.get(1),
                    jour: p.get(2),
                    heure: p.get(3),
                    lieu: p.get(4),
                    restants,
                });
            }
            out.push(CampagneManuelsDto {
                id,
                sorte,
                libelle,
                close,
                passages,
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// CDI-185 et 190 : campagne de distribution ou de retour, avec un passage daté par classe. Aucun envoi.
    pub async fn cdi_manuel_campagne_ouvrir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelleCampagneManuels,
    ) -> Result<Uuid, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        if !matches!(n.sorte.as_str(), "distribution" | "retour") {
            return Err(conflit("sorte de campagne inconnue"));
        }
        let libelle = n.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 120 {
            return Err(conflit(
                "donnez un nom à la campagne (120 caractères au plus)",
            ));
        }
        if n.passages.is_empty() || n.passages.len() > 100 {
            return Err(conflit("choisissez au moins une classe"));
        }
        if n.passages
            .iter()
            .any(|p| p.lieu.trim().chars().count() > 120)
        {
            return Err(conflit("lieu trop long"));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_manuel_campagne (id, etablissement_id, sorte, libelle, cree_par) VALUES ($1,$2,$3,$4,$5)")
            .bind(id)
            .bind(etab)
            .bind(&n.sorte)
            .bind(libelle)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for p in &n.passages {
            let connue: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_classe WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(etab)
            .bind(p.classe_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !connue {
                return Err(introuvable());
            }
            let ajoute = sqlx::query("INSERT INTO ent_manuel_passage (id, etablissement_id, campagne_id, classe_id, jour, heure, lieu) VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT DO NOTHING")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(p.classe_id)
                .bind(p.jour)
                .bind(p.heure)
                .bind(p.lieu.trim())
                .execute(&mut *tx)
                .await
                .map_err(db)?
                .rows_affected();
            if ajoute == 0 {
                return Err(conflit("une classe ne passe qu'une fois par campagne"));
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn cdi_manuel_campagne_clore_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_manuel_campagne SET close_le = now() WHERE etablissement_id = $1 AND id = $2 AND close_le IS NULL")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(introuvable());
        }
        Ok(())
    }

    pub async fn cdi_manuel_reglage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ReglageManuels, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let actif: Option<bool> = sqlx::query_scalar(
            "SELECT accuse_actif FROM ent_manuel_reglage WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ReglageManuels {
            accuse_actif: actif.unwrap_or(false),
        })
    }

    pub async fn cdi_manuel_regler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        r: ReglageManuels,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_manuel_reglage (etablissement_id, accuse_actif, modifie_par) VALUES ($1,$2,$3)
             ON CONFLICT (etablissement_id) DO UPDATE SET accuse_actif = $2, modifie_par = $3, modifie_le = now()",
        )
        .bind(etab)
        .bind(r.accuse_actif)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// CDI-187 : demande l'accusé de réception aux élèves d'une classe qui ont des manuels, et à leurs responsables. Une liste
    /// déjà confirmée ou déjà demandée à l'identique n'est pas redemandée. Rend le nombre d'élèves concernés.
    pub async fn cdi_manuel_accuses_demander_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe: Uuid,
    ) -> Result<i64, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let actif: Option<bool> = sqlx::query_scalar(
            "SELECT accuse_actif FROM ent_manuel_reglage WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if actif != Some(true) {
            return Err(conflit(
                "l'accusé de réception des manuels n'est pas activé",
            ));
        }
        let eleves: Vec<(Uuid, Vec<String>)> = sqlx::query_as(
            "SELECT r.eleve_id, array_agg(n.titre || ' (' || x.code_barres || ')' ORDER BY n.titre, x.code_barres)
               FROM ent_manuel_remise r
               JOIN ent_manuel_titre t ON t.etablissement_id = $1 AND t.id = r.titre_id
               JOIN ent_cdi_notice n ON n.etablissement_id = $1 AND n.id = t.notice_id
               JOIN ent_exemplaire x ON x.etablissement_id = $1 AND x.id = r.exemplaire_id
               JOIN ent_eleve el ON el.etablissement_id = $1 AND el.id = r.eleve_id AND COALESCE(el.motif_sortie, '') <> 'deces'
              WHERE r.etablissement_id = $1 AND r.rendu_le IS NULL AND EXISTS (SELECT 1 FROM ent_affectation a
                    WHERE a.etablissement_id = $1 AND a.eleve_id = r.eleve_id AND a.classe_id = $2
                      AND a.date_debut <= ent_aujourdhui_etab($1) AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1)))
              GROUP BY r.eleve_id",
        )
        .bind(etab)
        .bind(classe)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut n = 0;
        for (eleve, liste) in eleves {
            let derniere: Option<Vec<String>> = sqlx::query_scalar("SELECT liste FROM ent_manuel_accuse WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY cree_le DESC LIMIT 1")
                .bind(etab)
                .bind(eleve)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
            if derniere.as_ref() == Some(&liste) {
                continue;
            }
            // Une demande restée sans réponse est remplacée par la liste à jour.
            sqlx::query("DELETE FROM ent_manuel_accuse WHERE etablissement_id = $1 AND eleve_id = $2 AND accuse_le IS NULL")
                .bind(etab)
                .bind(eleve)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            let id = Uuid::new_v4();
            sqlx::query("INSERT INTO ent_manuel_accuse (id, etablissement_id, eleve_id, liste, demande_par) VALUES ($1,$2,$3,$4,$5)")
                .bind(id)
                .bind(etab)
                .bind(eleve)
                .bind(&liste)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            let mut comptes: Vec<Uuid> = sqlx::query_scalar("SELECT user_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id IS NOT NULL")
                .bind(etab)
                .bind(eleve)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
            comptes.extend(responsables_tx(&mut tx, etab, eleve).await?);
            let avis = Avis {
                etablissement_id: etab,
                kind: "manuels.a_confirmer",
                titre: "Manuels scolaires à confirmer",
                corps: "Des manuels ont été remis : merci d'en accuser réception dans ScolIA.",
                eleve_id: Some(eleve),
                objet_id: id,
                cle: format!("cdi:accuse:{id}"),
            };
            notifier_comptes(&mut tx, &avis, &comptes).await?;
            n += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Accusés demandés, ceux qui manquent d'abord.
    pub async fn cdi_manuel_accuses_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<AccuseManuelsDto>, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = sqlx::query(&format!("{ACCUSE_SELECT} WHERE ac.etablissement_id = $1 ORDER BY ac.accuse_le IS NOT NULL, el.nom, el.prenom LIMIT 500"))
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.iter().map(accuse_depuis).collect())
    }

    /// Mes manuels (élève reconnu par son compte).
    pub async fn cdi_mes_manuels_for_user(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<ManuelsEleveDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve: Option<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(user)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let r = match eleve {
            Some(e) => manuels_de_tx(&mut tx, etab, e).await?,
            None => ManuelsEleveDto {
                manuels: Vec::new(),
                accuse: None,
            },
        };
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Les manuels d'un enfant, pour un titulaire de l'autorité parentale.
    pub async fn cdi_manuels_enfant_for_user(
        &self,
        etab: Uuid,
        user: Uuid,
        eleve: Uuid,
    ) -> Result<ManuelsEleveDto, EntDbError> {
        if !parent_de_mineur(self, etab, user, eleve).await? {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = manuels_de_tx(&mut tx, etab, eleve).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Accusé de réception par l'élève ou un titulaire de l'autorité parentale.
    pub async fn cdi_manuel_accuser_for_user(
        &self,
        etab: Uuid,
        user: Uuid,
        id: Uuid,
    ) -> Result<NaiveDate, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve: Uuid = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_manuel_accuse WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let lui = compte_est_eleve_tx(&mut tx, etab, user, eleve).await?;
        tx.commit().await.map_err(db)?;
        if !lui && !parent_de_mineur(self, etab, user, eleve).await? {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let le: Option<NaiveDate> = sqlx::query_scalar(
            "UPDATE ent_manuel_accuse SET accuse_le = now(), accuse_par = $3 WHERE etablissement_id = $1 AND id = $2 AND accuse_le IS NULL
             RETURNING ent_aujourdhui_etab($1)",
        )
        .bind(etab)
        .bind(id)
        .bind(user)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        le.ok_or_else(|| conflit("la réception est déjà confirmée"))
    }
}
