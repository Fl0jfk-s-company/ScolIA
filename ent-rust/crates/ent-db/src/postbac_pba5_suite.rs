//! Socle 51, lot PBA5 (suite) : réglage de l'établissement (PBA-152, S-5100), liste des boursiers et de leur assiduité,
//! alerte « boursier passé en apprentissage ou parti » (PBA-159), listes de l'année (réouverture d'une liste signée),
//! information préalable de l'étudiant (PBA-266, R-PBA42), libre-service de l'étudiant (PBA-154) et destinataires qu'il
//! désigne (PBA-160).
//!
//! * lecture : `postbac.crous` (journalisée) ; réglage : direction (`postbac.crous.signer`) ;
//! * libre-service : le seul compte élève rattaché, sans droit de catalogue ; il ne lit que son propre dossier ;
//! * un avis ne porte **aucun motif** (lu derrière les droits, dans l'ENT) ; étudiant majeur : lui seul et les personnes qu'il a
//!   désignées (R-AS34) ; mineur : lui et les titulaires de l'autorité parentale ;
//! * le jour est celui de l'établissement (base).

use crate::internat_nuit::{conflit, db, refus};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::postbac_pba5::{introuvable, jour};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::NaiveDate;
use sqlx::PgConnection;
use uuid::Uuid;

pub const CANAUX_INFORMATION: [&str; 3] = ["application", "courrier", "main_propre"];
const NATURE_AVIS: &str = "postbac.bourse_assiduite";

/// Réglage de l'établissement ; sans ligne en base, les valeurs par défaut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::FromRow)]
pub struct ReglageBourse {
    /// Présence minimale, en pourcentage des demi-journées (S-5100).
    pub seuil_presence_pct: i32,
    /// Fenêtre glissante observée, en jours.
    pub periode_jours: i32,
    /// Délai de réponse au justificatif (S-5101).
    pub delai_justificatif_jours: i32,
    /// Délai laissé à l'étudiant entre l'information et la signature de la liste (0 : aucun).
    pub delai_information_jours: i32,
    /// Années pendant lesquelles les listes CROUS et leurs traces sont gardées.
    pub conservation_listes_ans: i32,
}

pub const REGLAGE_DEFAUT: ReglageBourse = ReglageBourse {
    seuil_presence_pct: 80,
    periode_jours: 30,
    delai_justificatif_jours: 8,
    delai_information_jours: 8,
    conservation_listes_ans: 3,
};

/// Taux de présence (entier, arrondi vers le bas) ; `None` sans aucune demi-journée constatée.
pub fn presence_pct(attendues: i64, manquees: i64) -> Option<i64> {
    (attendues > 0).then(|| (attendues - manquees.clamp(0, attendues)) * 100 / attendues)
}

/// Sous le seuil (comparaison exacte, sans arrondi).
pub fn sous_le_seuil(attendues: i64, manquees: i64, seuil_pct: i32) -> bool {
    attendues > 0
        && (attendues - manquees.clamp(0, attendues)) * 100 < i64::from(seuil_pct) * attendues
}

/// Un boursier actif de l'année, avec son assiduité sur la fenêtre et ses alertes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoursierSuivi {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub source: String,
    pub attendues: i64,
    pub manquees: i64,
    pub presence_pct: Option<i64>,
    pub sous_seuil: bool,
    pub premiere_absence: Option<NaiveDate>,
    /// La plus ancienne absence non justifiée a au moins un mois (R-PBA19).
    pub signalable: bool,
    /// Début d'une période d'apprentissage en cours ou à venir (PBA-159).
    pub apprenti_depuis: Option<NaiveDate>,
    /// Date de sortie d'un étudiant qui n'est plus scolarisé (PBA-159).
    pub parti_le: Option<NaiveDate>,
    /// Figure déjà sur une liste de l'année pour alternance ou abandon.
    pub deja_signale: bool,
}

#[derive(sqlx::FromRow)]
struct LigneSuivi {
    eleve_id: Uuid,
    nom: String,
    prenom: String,
    source: String,
    attendues: i64,
    manquees: i64,
    premiere_absence: Option<NaiveDate>,
    ancienne: bool,
    apprenti_depuis: Option<NaiveDate>,
    parti_le: Option<NaiveDate>,
    deja_signale: bool,
}

/// Une liste de l'année, pour la rouvrir après un rechargement.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct ResumeListeCrous {
    pub id: Uuid,
    pub preparee_le: NaiveDate,
    pub signee: bool,
    pub transmise: bool,
    pub lignes: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct MaDemande {
    pub id: Uuid,
    pub echeance: NaiveDate,
    pub repondue: bool,
    pub reponse_texte: Option<String>,
    pub issue: Option<String>,
    /// Une pièce est déjà jointe.
    pub piece: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct MonInformation {
    pub id: Uuid,
    pub nature: String,
    pub date_fait: NaiveDate,
    pub informe_le: NaiveDate,
    pub repondre_avant: NaiveDate,
    pub observation: Option<String>,
    pub liste_signee: bool,
}

/// Une personne (responsable rattaché) désignable ou désignée.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Personne {
    pub user_id: Uuid,
    pub nom: String,
    /// Identifiant de la désignation active, sinon absent.
    pub designation_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MonDossierBourse {
    pub boursier: bool,
    pub majeur: bool,
    pub demandes: Vec<MaDemande>,
    pub informations: Vec<MonInformation>,
    /// Vide pour un mineur : rien à désigner.
    pub personnes: Vec<Personne>,
}

pub(crate) async fn lire_reglage(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<ReglageBourse, EntDbError> {
    let r: Option<ReglageBourse> = sqlx::query_as(
        "SELECT seuil_presence_pct, periode_jours, delai_justificatif_jours, delai_information_jours, conservation_listes_ans \
           FROM ent_postbac_reglage_bourse WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(r.unwrap_or(REGLAGE_DEFAUT))
}

/// Comptes à prévenir pour un étudiant (voir l'en-tête du module).
async fn comptes_a_prevenir(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
) -> Result<Vec<Uuid>, EntDbError> {
    let l: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT ec.user_id FROM ent_eleve_compte ec WHERE ec.etablissement_id = $1 AND ec.eleve_id = $2 \
         UNION \
         SELECT l.user_id FROM ent_eleve_lien_sollicitable l \
           JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id \
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.user_id IS NOT NULL \
            AND CASE WHEN COALESCE(ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, $3), false) \
                     THEN EXISTS (SELECT 1 FROM ent_postbac_designation d WHERE d.etablissement_id = l.etablissement_id \
                                    AND d.eleve_id = l.eleve_id AND d.user_id = l.user_id AND d.revoque_le IS NULL) \
                     ELSE l.autorite_parentale END",
    )
    .bind(etab)
    .bind(eleve)
    .bind(jour)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter().map(|(u,)| u).collect())
}

/// Avis sans motif : il renvoie à l'espace de l'étudiant.
pub(crate) async fn prevenir(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    objet: Uuid,
    jour: NaiveDate,
    titre: &str,
    corps: &str,
) -> Result<(), EntDbError> {
    let comptes = comptes_a_prevenir(conn, etab, eleve, jour).await?;
    let avis = Avis {
        etablissement_id: etab,
        kind: NATURE_AVIS,
        titre,
        corps,
        eleve_id: Some(eleve),
        objet_id: objet,
        cle: format!("bourse-assiduite:{objet}"),
    };
    notifier_comptes(conn, &avis, &comptes).await?;
    Ok(())
}

async fn mes_eleves(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    let l: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(user)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter().map(|(e,)| e).collect())
}

async fn est_majeur(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
) -> Result<bool, EntDbError> {
    let (m,): (bool,) = sqlx::query_as(
        "SELECT COALESCE(ent_eleve_est_majeur(date_naissance, date_naissance_precision, date_naissance_statut, $3), false) \
           FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .bind(jour)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(m)
}

fn texte_borne(t: &str) -> Result<&str, EntDbError> {
    let t = t.trim();
    if t.is_empty() || t.chars().count() > 2000 {
        return Err(refus("texte vide ou trop long (2000 caractères)"));
    }
    Ok(t)
}

impl PgEnt {
    /// Réglage de l'établissement (défauts si jamais posé).
    pub async fn postbac_bourse_reglage(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ReglageBourse, EntDbError> {
        self.crous_exiger(etab, acteur, role, false).await?;
        let mut conn = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        lire_reglage(&mut conn, etab).await
    }

    /// Pose le réglage (direction).
    pub async fn postbac_bourse_reglage_ecrire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        r: ReglageBourse,
    ) -> Result<(), EntDbError> {
        self.crous_exiger(etab, acteur, role, true).await?;
        if !(1..=100).contains(&r.seuil_presence_pct) {
            return Err(refus("seuil de présence : de 1 à 100 %"));
        }
        if !(7..=366).contains(&r.periode_jours) {
            return Err(refus("période observée : de 7 à 366 jours"));
        }
        if !(1..=60).contains(&r.delai_justificatif_jours)
            || !(0..=60).contains(&r.delai_information_jours)
        {
            return Err(refus(
                "délais : de 1 à 60 jours (justificatif), de 0 à 60 jours (information)",
            ));
        }
        if !(1..=10).contains(&r.conservation_listes_ans) {
            return Err(refus("conservation des listes : de 1 à 10 ans"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_postbac_reglage_bourse (etablissement_id, seuil_presence_pct, periode_jours, delai_justificatif_jours, \
                    delai_information_jours, modifie_par_user_id, conservation_listes_ans) VALUES ($1,$2,$3,$4,$5,$6,$7) \
             ON CONFLICT (etablissement_id) DO UPDATE SET seuil_presence_pct = EXCLUDED.seuil_presence_pct, \
                    periode_jours = EXCLUDED.periode_jours, delai_justificatif_jours = EXCLUDED.delai_justificatif_jours, \
                    delai_information_jours = EXCLUDED.delai_information_jours, modifie_le = now(), \
                    modifie_par_user_id = EXCLUDED.modifie_par_user_id, conservation_listes_ans = EXCLUDED.conservation_listes_ans",
        )
        .bind(etab)
        .bind(r.seuil_presence_pct)
        .bind(r.periode_jours)
        .bind(r.delai_justificatif_jours)
        .bind(r.delai_information_jours)
        .bind(acteur)
        .bind(r.conservation_listes_ans)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Passage planifié : efface, dans chaque établissement, les listes CROUS plus anciennes que la durée de conservation,
    /// avec leurs lignes, informations, demandes de justificatif et fichiers. Rend le nombre de listes effacées.
    pub async fn purger_listes_crous(&self, jour: NaiveDate) -> Result<u64, EntDbError> {
        let mut total = 0;
        for etab in crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("postbac_purge_crous"),
        )
        .await
        .map_err(db)?
        {
            total += self.purger_listes_crous_etablissement(etab, jour).await?;
        }
        Ok(total)
    }

    pub async fn purger_listes_crous_etablissement(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<u64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ans = lire_reglage(&mut tx, etab).await?.conservation_listes_ans;
        let limite = jour - chrono::Months::new(12 * ans.clamp(1, 10) as u32);
        sqlx::query("SELECT set_config('ent.purge_postbac', 'on', true)")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let listes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_postbac_liste_crous
              WHERE etablissement_id = $1 AND COALESCE(transmis_le, signe_le, prepare_le)::date < $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(limite)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Un gel ou une demande de droit ouverte sur un étudiant retient tout ce qui le nomme (une liste signée ne se
        // découpe pas). Le verrou fait attendre un gel posé pendant l'effacement.
        crate::conservation_effacement::verrouiller_destruction(&mut tx, etab).await?;
        let nommes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_postbac_liste_crous_ligne WHERE etablissement_id = $1 AND liste_id = ANY($2)
             UNION SELECT eleve_id FROM ent_postbac_justificatif_demande WHERE etablissement_id = $1",
        )
        .bind(etab)
        .bind(&listes)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut retenus = Vec::new();
        for eleve in nommes {
            if crate::conservation_moteur::blocage_sort_final(&mut tx, etab, "eleve", eleve)
                .await?
                .is_some()
            {
                retenus.push(eleve);
            }
        }
        let listes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT l FROM unnest($2::uuid[]) AS l WHERE NOT EXISTS (SELECT 1 FROM ent_postbac_liste_crous_ligne x
                  WHERE x.etablissement_id = $1 AND x.liste_id = l AND x.eleve_id = ANY($3))",
        )
        .bind(etab)
        .bind(&listes)
        .bind(&retenus)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for sql in [
            "DELETE FROM ent_postbac_info_crous WHERE etablissement_id = $1 AND liste_id = ANY($2)",
            "DELETE FROM ent_postbac_liste_crous_ligne WHERE etablissement_id = $1 AND liste_id = ANY($2)",
        ] {
            sqlx::query(sql).bind(etab).bind(&listes).execute(&mut *tx).await.map_err(db)?;
        }
        sqlx::query(
            "DELETE FROM ent_postbac_liste_crous WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(&listes)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "DELETE FROM ent_postbac_justificatif_demande d
              WHERE d.etablissement_id = $1 AND COALESCE(d.conclu_le, d.demande_le)::date < $2
                AND d.eleve_id <> ALL($3)
                AND NOT EXISTS (SELECT 1 FROM ent_postbac_liste_crous_ligne x
                                 WHERE x.etablissement_id = d.etablissement_id AND x.demande_id = d.id)",
        )
        .bind(etab)
        .bind(limite)
        .bind(&retenus)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        // Les fichiers que plus rien ne désigne sont détruits ; un échec est repris par le passage quotidien.
        self.balayer_fichiers_crous(etab, jour).await?;
        Ok(listes.len() as u64)
    }

    /// PBA-152 et PBA-159 : boursiers actifs de l'année avec leur assiduité sur la fenêtre réglée (les jours dispensés sont
    /// écartés, R-PBA21) ; ceux sous le seuil ou en alerte d'abord. Consultation journalisée.
    pub async fn postbac_boursiers_suivi(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<Vec<BoursierSuivi>, EntDbError> {
        self.crous_exiger(etab, acteur, role, false).await?;
        let mut conn = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let j = jour(&mut conn, etab).await?;
        let r = lire_reglage(&mut conn, etab).await?;
        let lignes: Vec<LigneSuivi> = sqlx::query_as(
            "WITH b AS (SELECT eleve_id, source FROM ent_postbac_boursier \
                         WHERE etablissement_id = $1 AND annee_id = $2 AND retire_le IS NULL), \
             attendu AS ( \
                SELECT l.eleve_id, a.jour, CASE WHEN COALESCE(a.heure_debut, c.heure_debut) < time '12:00' THEN 'matin' ELSE 'apres_midi' END AS periode \
                  FROM ent_appel a \
                  JOIN ent_appel_ligne l ON l.etablissement_id = a.etablissement_id AND l.appel_id = a.id \
                  JOIN b ON b.eleve_id = l.eleve_id \
             LEFT JOIN ent_edt_creneau c ON c.etablissement_id = a.etablissement_id AND c.id = a.creneau_id \
                 WHERE a.etablissement_id = $1 AND a.etat = 'valide' AND a.jour > $3::date - $4::int AND a.jour <= $3 \
                   AND COALESCE(a.heure_debut, c.heure_debut) IS NOT NULL \
                UNION \
                SELECT d.eleve_id, d.jour, d.periode FROM ent_asd_demi_journee d JOIN b ON b.eleve_id = d.eleve_id \
                 WHERE d.etablissement_id = $1 AND d.compte AND d.jour > $3::date - $4::int AND d.jour <= $3), \
             utile AS (SELECT x.* FROM attendu x WHERE NOT EXISTS (SELECT 1 FROM ent_postbac_dispense_assiduite p \
                         WHERE p.etablissement_id = $1 AND p.eleve_id = x.eleve_id AND p.du <= x.jour AND p.au >= x.jour)), \
             compte AS (SELECT u.eleve_id, count(*) AS attendues, \
                               count(*) FILTER (WHERE d.non_justifiee) AS manquees \
                          FROM utile u \
                     LEFT JOIN ent_asd_demi_journee d ON d.etablissement_id = $1 AND d.eleve_id = u.eleve_id \
                           AND d.jour = u.jour AND d.periode = u.periode AND d.compte \
                         GROUP BY u.eleve_id), \
             premiere AS (SELECT d.eleve_id, min(d.jour) AS jour FROM ent_asd_demi_journee d JOIN b ON b.eleve_id = d.eleve_id \
                           WHERE d.etablissement_id = $1 AND d.compte AND d.non_justifiee AND d.jour <= $3 \
                             AND d.jour >= (SELECT date_debut FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2) \
                             AND NOT EXISTS (SELECT 1 FROM ent_postbac_dispense_assiduite p WHERE p.etablissement_id = $1 \
                                              AND p.eleve_id = d.eleve_id AND p.du <= d.jour AND p.au >= d.jour) \
                           GROUP BY d.eleve_id) \
             SELECT b.eleve_id, e.nom, e.prenom, b.source, COALESCE(n.attendues, 0) AS attendues, COALESCE(n.manquees, 0) AS manquees, \
                    p.jour AS premiere_absence, COALESCE(p.jour <= ($3::date - INTERVAL '1 month')::date, false) AS ancienne, \
                    (SELECT min(s.du) FROM ent_eleve_statut s WHERE s.etablissement_id = $1 AND s.eleve_id = b.eleve_id \
                        AND s.statut IN ('apprenti', 'apprenti_sans_contrat') AND (s.au IS NULL OR s.au > $3)) AS apprenti_depuis, \
                    CASE WHEN NOT EXISTS (SELECT 1 FROM ent_eleve_scolarisation s WHERE s.etablissement_id = $1 AND s.eleve_id = b.eleve_id \
                                            AND s.date_entree <= $3 AND (s.date_sortie IS NULL OR s.date_sortie > $3)) \
                         THEN (SELECT max(s.date_sortie) FROM ent_eleve_scolarisation s WHERE s.etablissement_id = $1 \
                                AND s.eleve_id = b.eleve_id AND s.date_sortie <= $3) END AS parti_le, \
                    EXISTS (SELECT 1 FROM ent_postbac_liste_crous_ligne x \
                              JOIN ent_postbac_liste_crous l ON l.etablissement_id = x.etablissement_id AND l.id = x.liste_id \
                             WHERE x.etablissement_id = $1 AND l.annee_id = $2 AND x.eleve_id = b.eleve_id \
                               AND x.nature IN ('alternance', 'abandon')) AS deja_signale \
               FROM b \
               JOIN ent_eleve e ON e.etablissement_id = $1 AND e.id = b.eleve_id \
          LEFT JOIN compte n ON n.eleve_id = b.eleve_id \
          LEFT JOIN premiere p ON p.eleve_id = b.eleve_id \
              ORDER BY e.nom, e.prenom, b.eleve_id LIMIT 2000",
        )
        .bind(etab)
        .bind(annee)
        .bind(j)
        .bind(r.periode_jours)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        // Élève protégé : un tiers, même gestionnaire, ne le voit pas dans la liste.
        let ids: Vec<Uuid> = lignes.iter().map(|x| x.eleve_id).collect();
        let caches = self
            .eleves_caches_au_tiers_conn(&mut conn, etab, acteur, role, &ids)
            .await?;
        drop(conn);
        self.tracer_consultation(
            etab,
            acteur,
            role,
            None,
            "boursiers_assiduite",
            "Consultation de l'assiduité des boursiers",
            false,
        )
        .await?;
        let mut v: Vec<BoursierSuivi> = lignes
            .into_iter()
            .filter(|x| !caches.contains(&x.eleve_id))
            .map(|x| {
                let sous = sous_le_seuil(x.attendues, x.manquees, r.seuil_presence_pct);
                BoursierSuivi {
                    eleve_id: x.eleve_id,
                    nom: x.nom,
                    prenom: x.prenom,
                    source: x.source,
                    attendues: x.attendues,
                    manquees: x.manquees,
                    presence_pct: presence_pct(x.attendues, x.manquees),
                    sous_seuil: sous,
                    premiere_absence: x.premiere_absence,
                    signalable: x.ancienne,
                    apprenti_depuis: x.apprenti_depuis,
                    parti_le: x.parti_le,
                    deja_signale: x.deja_signale,
                }
            })
            .collect();
        // Tri stable : les situations à traiter d'abord, l'ordre alphabétique ensuite.
        v.sort_by_key(|b| {
            !(b.sous_seuil
                || ((b.apprenti_depuis.is_some() || b.parti_le.is_some()) && !b.deja_signale))
        });
        Ok(v)
    }

    /// Listes de l'année, la plus récente d'abord : une liste signée se rouvre après un rechargement.
    pub async fn postbac_listes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<Vec<ResumeListeCrous>, EntDbError> {
        self.crous_exiger(etab, acteur, role, false).await?;
        let mut conn = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT l.id, (l.prepare_le AT TIME ZONE 'Europe/Paris')::date AS preparee_le, l.signe_le IS NOT NULL AS signee, \
                    l.transmis_le IS NOT NULL AS transmise, \
                    (SELECT count(*) FROM ent_postbac_liste_crous_ligne x WHERE x.etablissement_id = l.etablissement_id AND x.liste_id = l.id) AS lignes \
               FROM ent_postbac_liste_crous l WHERE l.etablissement_id = $1 AND l.annee_id = $2 ORDER BY l.prepare_le DESC, l.id LIMIT 200",
        )
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)
    }

    /// PBA-266 (R-PBA42) : informe l'étudiant qu'il figure sur la liste en préparation ; le délai réglé court de ce jour.
    pub async fn postbac_liste_informer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        ligne: Uuid,
        canal: &str,
    ) -> Result<NaiveDate, EntDbError> {
        self.crous_exiger(etab, acteur, role, false).await?;
        if !CANAUX_INFORMATION.contains(&canal) {
            return Err(refus("mode d'information inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, Uuid, String, NaiveDate, bool)> = sqlx::query_as(
            "SELECT x.liste_id, x.eleve_id, x.nature, x.date_fait, l.signe_le IS NOT NULL FROM ent_postbac_liste_crous_ligne x \
               JOIN ent_postbac_liste_crous l ON l.etablissement_id = x.etablissement_id AND l.id = x.liste_id \
              WHERE x.etablissement_id = $1 AND x.id = $2",
        )
        .bind(etab)
        .bind(ligne)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (liste, eleve, nature, date_fait, signee) = l.ok_or_else(introuvable)?;
        if signee {
            return Err(conflit("liste signée : figée"));
        }
        if canal == "application" {
            let c: Option<(Uuid,)> =
                sqlx::query_as("SELECT user_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2 LIMIT 1")
                    .bind(etab)
                    .bind(eleve)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
            if c.is_none() {
                return Err(conflit(
                    "l'étudiant n'a pas de compte : informer par courrier ou en main propre",
                ));
            }
        }
        let j = jour(&mut tx, etab).await?;
        let delai = lire_reglage(&mut tx, etab).await?.delai_information_jours;
        let id = Uuid::new_v4();
        let r: Option<(NaiveDate,)> = sqlx::query_as(
            "INSERT INTO ent_postbac_info_crous (id, etablissement_id, liste_id, eleve_id, nature, date_fait, canal, informe_le, \
                    delai_jours, repondre_avant, informe_par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$8 + $9::int,$10) \
             ON CONFLICT (etablissement_id, liste_id, eleve_id, nature, date_fait) DO NOTHING RETURNING repondre_avant",
        )
        .bind(id)
        .bind(etab)
        .bind(liste)
        .bind(eleve)
        .bind(&nature)
        .bind(date_fait)
        .bind(canal)
        .bind(j)
        .bind(delai)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (avant,) = r.ok_or_else(|| conflit("l'étudiant est déjà informé pour ce fait"))?;
        if canal == "application" {
            prevenir(
                &mut tx,
                etab,
                eleve,
                id,
                j,
                "Bourse : une information à lire",
                "Une information sur votre assiduité d'étudiant boursier vous attend. L'étudiant répond depuis « Mon assiduité de boursier » avant la date indiquée ; le secrétariat peut vous renseigner.",
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(avant)
    }

    /// Libre-service : le dossier boursier de l'étudiant connecté (rien pour un compte sans élève).
    pub async fn postbac_mon_dossier_bourse(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<MonDossierBourse, EntDbError> {
        let mut conn = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let Some(eleve) = mes_eleves(&mut conn, etab, user).await?.first().copied() else {
            return Ok(MonDossierBourse::default());
        };
        let j = jour(&mut conn, etab).await?;
        let (boursier,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_postbac_boursier b JOIN ent_annee_scolaire a \
                    ON a.etablissement_id = b.etablissement_id AND a.id = b.annee_id AND a.courante \
                  WHERE b.etablissement_id = $1 AND b.eleve_id = $2 AND b.retire_le IS NULL)",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        let demandes: Vec<MaDemande> = sqlx::query_as(
            "SELECT id, echeance, repondu_le IS NOT NULL AS repondue, reponse_texte, issue, objet_id IS NOT NULL AS piece FROM ent_postbac_justificatif_demande \
              WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY (issue IS NULL) DESC, echeance DESC, id LIMIT 100",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let informations: Vec<MonInformation> = sqlx::query_as(
            "SELECT i.id, i.nature, i.date_fait, i.informe_le, i.repondre_avant, i.observation, l.signe_le IS NOT NULL AS liste_signee \
               FROM ent_postbac_info_crous i \
               JOIN ent_postbac_liste_crous l ON l.etablissement_id = i.etablissement_id AND l.id = i.liste_id \
              WHERE i.etablissement_id = $1 AND i.eleve_id = $2 ORDER BY i.informe_le DESC, i.id LIMIT 100",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let majeur = est_majeur(&mut conn, etab, eleve, j).await?;
        let personnes: Vec<Personne> = if majeur {
            sqlx::query_as(
                "SELECT l.user_id, COALESCE(NULLIF(btrim(concat_ws(' ', p.prenom, p.nom)), ''), 'Responsable') AS nom, d.id AS designation_id \
                   FROM ent_eleve_lien_sollicitable l \
              LEFT JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id \
              LEFT JOIN ent_postbac_designation d ON d.etablissement_id = l.etablissement_id AND d.eleve_id = l.eleve_id \
                    AND d.user_id = l.user_id AND d.revoque_le IS NULL \
                  WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.user_id IS NOT NULL ORDER BY nom, l.user_id",
            )
            .bind(etab)
            .bind(eleve)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?
        } else {
            Vec::new()
        };
        Ok(MonDossierBourse {
            boursier,
            majeur,
            demandes,
            informations,
            personnes,
        })
    }

    /// PBA-154 : l'étudiant répond par écrit à sa demande de justificatif (une fois ; la conclusion reste à la vie scolaire).
    pub async fn postbac_mon_justificatif_repondre(
        &self,
        etab: Uuid,
        user: Uuid,
        demande: Uuid,
        texte: &str,
    ) -> Result<(), EntDbError> {
        let texte = texte_borne(texte)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_postbac_justificatif_demande d SET repondu_le = now(), reponse_texte = $4 \
              WHERE d.etablissement_id = $1 AND d.id = $2 AND d.issue IS NULL AND d.repondu_le IS NULL \
                AND EXISTS (SELECT 1 FROM ent_eleve_compte c WHERE c.etablissement_id = $1 AND c.user_id = $3 AND c.eleve_id = d.eleve_id)",
        )
        .bind(etab)
        .bind(demande)
        .bind(user)
        .bind(texte)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// PBA-266 : l'étudiant présente ses observations sur son inscription à la liste (une fois, tant qu'elle n'est pas signée).
    pub async fn postbac_mon_observation(
        &self,
        etab: Uuid,
        user: Uuid,
        information: Uuid,
        texte: &str,
    ) -> Result<(), EntDbError> {
        let texte = texte_borne(texte)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_postbac_info_crous i SET observation = $4, observation_le = now() \
              WHERE i.etablissement_id = $1 AND i.id = $2 AND i.observation IS NULL \
                AND EXISTS (SELECT 1 FROM ent_eleve_compte c WHERE c.etablissement_id = $1 AND c.user_id = $3 AND c.eleve_id = i.eleve_id) \
                AND EXISTS (SELECT 1 FROM ent_postbac_liste_crous l WHERE l.etablissement_id = $1 AND l.id = i.liste_id AND l.signe_le IS NULL)",
        )
        .bind(etab)
        .bind(information)
        .bind(user)
        .bind(texte)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// PBA-160 : l'étudiant **majeur** désigne un responsable rattaché comme destinataire de ces avis (révocable).
    pub async fn postbac_designer(
        &self,
        etab: Uuid,
        user: Uuid,
        personne: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve = mes_eleves(&mut tx, etab, user)
            .await?
            .first()
            .copied()
            .ok_or(EntDbError::Forbidden)?;
        let j = jour(&mut tx, etab).await?;
        if !est_majeur(&mut tx, etab, eleve, j).await? {
            return Err(EntDbError::Forbidden);
        }
        let l: Option<(Uuid,)> = sqlx::query_as(
            "SELECT user_id FROM ent_eleve_lien_sollicitable WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3 LIMIT 1",
        )
        .bind(etab)
        .bind(eleve)
        .bind(personne)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if l.is_none() {
            return Err(introuvable());
        }
        sqlx::query(
            "INSERT INTO ent_postbac_designation (id, etablissement_id, eleve_id, user_id, designe_par_user_id) VALUES ($1,$2,$3,$4,$5) \
             ON CONFLICT (etablissement_id, eleve_id, user_id) WHERE revoque_le IS NULL DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(personne)
        .bind(user)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// PBA-160 : retire une désignation (le seul étudiant qu'elle concerne).
    pub async fn postbac_designation_revoquer(
        &self,
        etab: Uuid,
        user: Uuid,
        designation: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_postbac_designation d SET revoque_le = now() WHERE d.etablissement_id = $1 AND d.id = $2 AND d.revoque_le IS NULL \
                AND EXISTS (SELECT 1 FROM ent_eleve_compte c WHERE c.etablissement_id = $1 AND c.user_id = $3 AND c.eleve_id = d.eleve_id)",
        )
        .bind(etab)
        .bind(designation)
        .bind(user)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taux_de_presence_et_seuil() {
        assert_eq!(presence_pct(0, 0), None);
        assert_eq!(presence_pct(40, 8), Some(80));
        assert!(
            !sous_le_seuil(40, 8, 80),
            "80 % atteint : pas sous le seuil"
        );
        assert!(sous_le_seuil(40, 9, 80));
        assert!(!sous_le_seuil(0, 0, 80));
        assert_eq!(presence_pct(3, 1), Some(66));
    }
}
