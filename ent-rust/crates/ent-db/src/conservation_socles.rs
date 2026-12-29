//! **Ce que la fin de conservation traite réellement** (socle 27, L26 ; RGP-176, RGP-260, RGP-261, RGP-267, RGP-271, RGP-286).
//!
//! Une ligne de [`GENRES`] par catégorie : quels objets ont fini leur utilité et depuis quand, ce que l'élimination retire,
//! comment on vérifie qu'il ne reste rien. Rien ne part d'ici sans un lot relu, validé et visé (R-RG4, R-RG6, R-RG7) : la base
//! ne lève ses gardes « ajout seul » que pour un objet d'un lot en exécution (`ent_sort_final_en_cours`, migration 7267).
//!
//! Les autres catégories du catalogue ont leur propre nettoyage (`conservation_nettoyages`) ou n'ont aucune échéance proche :
//! elles se conservent, et l'écran le dit.

use crate::conservation_execution::{ExecuteurSortFinal, PortFuture, Resultat};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::NaiveDate;
use sqlx::{PgConnection, PgPool, Row};
use uuid::Uuid;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

pub(crate) struct Genre {
    pub categorie: &'static str,
    pub objet_type: &'static str,
    /// `destruction` ou `anonymisation` : ce que voit la personne qui relit.
    pub sort: &'static str,
    /// Ce que l'exécution fait, en clair.
    pub effet: &'static str,
    /// Objets dont l'utilité a commencé à courir : `(objet_id, eleve_id, le)`. `$1` établissement, `$2` jour.
    faits: &'static str,
    /// Fichiers du stockage qui partent avec l'objet (`$1`, `$2`), relevés avant de supprimer leur fiche.
    fichiers: &'static [&'static str],
    /// `$1` établissement, `$2` objet. Dans l'ordre, dans une seule transaction.
    retirer: &'static [&'static str],
    /// Nombre de lignes qui subsistent (`$1`, `$2`).
    reste: &'static str,
    /// Libellé lisible de l'objet (`$1`, `$2`) : un nom, une année.
    pub libelle: &'static str,
}

/// Une année de scolarité d'un élève, close : la fin de l'année fait partir la durée.
const FAITS_ANNEE: &str = "SELECT i.id AS objet_id, i.eleve_id, a.date_fin AS le
     FROM ent_eleve_inscription i
     JOIN ent_annee_scolaire a ON a.etablissement_id = i.etablissement_id AND a.id = i.annee_id
    WHERE i.etablissement_id = $1 AND a.date_fin < $2 AND NOT a.courante";
const LIBELLE_ANNEE: &str = "SELECT e.nom || ' ' || e.prenom || ', ' || a.libelle
     FROM ent_eleve_inscription i
     JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id AND e.id = i.eleve_id
     JOIN ent_annee_scolaire a ON a.etablissement_id = i.etablissement_id AND a.id = i.annee_id
    WHERE i.etablissement_id = $1 AND i.id = $2";

pub(crate) const GENRES: &[Genre] = &[
    Genre {
        categorie: "vs.justificatif",
        objet_type: "annee_eleve",
        sort: "destruction",
        effet: "Les mots d'excuse, déclarations et justificatifs d'absence de l'année sont supprimés. Les absences elles-mêmes restent.",
        faits: FAITS_ANNEE,
        fichiers: &["SELECT j.cle_objet FROM ent_asd_justificatif j
               JOIN ent_absence b ON b.etablissement_id = $1 AND b.id = j.absence_id
               JOIN ent_eleve_inscription i ON i.etablissement_id = $1 AND i.id = $2 AND i.eleve_id = b.eleve_id
               JOIN ent_annee_scolaire a ON a.etablissement_id = $1 AND a.id = i.annee_id
              WHERE j.etablissement_id = $1 AND j.cle_objet IS NOT NULL AND b.debut BETWEEN a.date_debut AND a.date_fin"],
        retirer: &[
            "DELETE FROM ent_asd_justificatif_lecture l USING ent_asd_justificatif j, ent_absence b, ent_eleve_inscription i, ent_annee_scolaire a
              WHERE l.etablissement_id = $1 AND j.etablissement_id = $1 AND b.etablissement_id = $1 AND i.etablissement_id = $1
                AND a.etablissement_id = $1 AND i.id = $2 AND a.id = i.annee_id AND b.eleve_id = i.eleve_id
                AND b.debut BETWEEN a.date_debut AND a.date_fin AND j.absence_id = b.id AND l.justificatif_id = j.id",
            "DELETE FROM ent_asd_justificatif j USING ent_absence b, ent_eleve_inscription i, ent_annee_scolaire a
              WHERE j.etablissement_id = $1 AND b.etablissement_id = $1 AND i.etablissement_id = $1 AND a.etablissement_id = $1
                AND i.id = $2 AND a.id = i.annee_id AND b.eleve_id = i.eleve_id
                AND b.debut BETWEEN a.date_debut AND a.date_fin AND j.absence_id = b.id",
            "DELETE FROM ent_absence_declaration d USING ent_eleve_inscription i, ent_annee_scolaire a
              WHERE d.etablissement_id = $1 AND i.etablissement_id = $1 AND a.etablissement_id = $1 AND i.id = $2
                AND a.id = i.annee_id AND d.eleve_id = i.eleve_id AND d.debut_jour BETWEEN a.date_debut AND a.date_fin",
        ],
        reste: "SELECT (SELECT count(*) FROM ent_absence_declaration d
                         WHERE d.etablissement_id = $1 AND d.eleve_id = i.eleve_id AND d.debut_jour BETWEEN a.date_debut AND a.date_fin)
                     + (SELECT count(*) FROM ent_asd_justificatif j JOIN ent_absence b ON b.etablissement_id = $1 AND b.id = j.absence_id
                         WHERE j.etablissement_id = $1 AND b.eleve_id = i.eleve_id AND b.debut BETWEEN a.date_debut AND a.date_fin)
                  FROM ent_eleve_inscription i
                  JOIN ent_annee_scolaire a ON a.etablissement_id = $1 AND a.id = i.annee_id
                 WHERE i.etablissement_id = $1 AND i.id = $2",
        libelle: LIBELLE_ANNEE,
    },
    Genre {
        categorie: "eva.note",
        objet_type: "annee_eleve",
        sort: "destruction",
        effet: "Les notes de l'année sont supprimées. Les bulletins et relevés restent.",
        faits: FAITS_ANNEE,
        fichiers: &[],
        retirer: &[
            "DELETE FROM ent_note_correction c USING ent_note_archive n, ent_eleve_inscription i, ent_annee_scolaire a
              WHERE c.etablissement_id = $1 AND n.etablissement_id = $1 AND i.etablissement_id = $1 AND a.etablissement_id = $1
                AND i.id = $2 AND a.id = i.annee_id AND n.eleve_id = i.eleve_id
                AND n.date_note BETWEEN a.date_debut AND a.date_fin AND c.note_id = n.id",
            "DELETE FROM ent_note_archive n USING ent_eleve_inscription i, ent_annee_scolaire a
              WHERE n.etablissement_id = $1 AND i.etablissement_id = $1 AND a.etablissement_id = $1 AND i.id = $2
                AND a.id = i.annee_id AND n.eleve_id = i.eleve_id AND n.date_note BETWEEN a.date_debut AND a.date_fin",
        ],
        reste: "SELECT count(*) FROM ent_note_archive n
                  JOIN ent_eleve_inscription i ON i.etablissement_id = $1 AND i.eleve_id = n.eleve_id
                  JOIN ent_annee_scolaire a ON a.etablissement_id = $1 AND a.id = i.annee_id
                 WHERE n.etablissement_id = $1 AND i.id = $2 AND n.date_note BETWEEN a.date_debut AND a.date_fin",
        libelle: LIBELLE_ANNEE,
    },
    Genre {
        categorie: "sta.stage",
        objet_type: "stage",
        sort: "destruction",
        effet: "Le stage, son suivi et ses horaires sont supprimés. L'entreprise reste au carnet d'adresses.",
        faits: "SELECT s.id AS objet_id, s.eleve_id, s.au AS le FROM ent_stage s
                 WHERE s.etablissement_id = $1 AND s.au < $2",
        // Horaires, exceptions et activités suivent le stage (clés en cascade).
        fichiers: &[],
        retirer: &[
            "DELETE FROM ent_stage_fait WHERE etablissement_id = $1 AND stage_id = $2",
            "DELETE FROM ent_stage_convention WHERE etablissement_id = $1 AND stage_id = $2",
            "DELETE FROM ent_stage WHERE etablissement_id = $1 AND id = $2",
        ],
        reste: "SELECT count(*) FROM ent_stage WHERE etablissement_id = $1 AND id = $2",
        libelle: "SELECT e.nom || ' ' || e.prenom || ', stage du ' || COALESCE(to_char(s.du, 'DD/MM/YYYY'), '?')
                    FROM ent_stage s JOIN ent_eleve e ON e.etablissement_id = $1 AND e.id = s.eleve_id
                   WHERE s.etablissement_id = $1 AND s.id = $2",
    },
    Genre {
        categorie: "scol.dossier",
        objet_type: "eleve",
        sort: "anonymisation",
        effet: "Nom, naissance, coordonnées, photo, identifiants, responsables, documents et bulletins sont effacés. Il reste une \
                ligne « Ancien élève » sans identité, pour les effectifs.",
        faits: "SELECT e.id AS objet_id, e.id AS eleve_id, max(s.date_sortie) AS le
                  FROM ent_eleve e JOIN ent_eleve_scolarisation s ON s.etablissement_id = e.etablissement_id AND s.eleve_id = e.id
                 WHERE e.etablissement_id = $1 AND e.fusionne_dans IS NULL AND NOT public.cons_eleve_present($1, e.id, $2)
                 GROUP BY e.id HAVING bool_and(s.date_sortie IS NOT NULL) AND max(s.date_sortie) < $2",
        fichiers: &[
            "SELECT storage_key FROM ent_eleve_document WHERE etablissement_id = $1 AND eleve_id = $2 AND storage_key IS NOT NULL",
            "SELECT storage_key FROM ent_bulletin WHERE etablissement_id = $1 AND eleve_id = $2 AND storage_key NOT LIKE 'efface/%'",
            "SELECT object_key FROM ent_eleve_photo WHERE etablissement_id = $1 AND eleve_id = $2",
        ],
        retirer: &[
            "DELETE FROM ent_eleve_identite_scellee WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_eleve_coordonnee_verification WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_eleve_coordonnee WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_eleve_proposition_champ c USING ent_eleve_proposition p
              WHERE c.etablissement_id = $1 AND p.etablissement_id = $1 AND p.eleve_id = $2 AND c.proposition_id = p.id",
            "DELETE FROM ent_eleve_proposition WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_eleve_capacite WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_eleve_confidentialite WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_eleve_photo_refus WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_eleve_contact_urgence WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_eleve_residence_exception WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_eleve_residence WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_eleve_invitation WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_eleve_assurance WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_eleve_majorite_evenement WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_eleve_mobilite WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_eleve_identite_a_traiter WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_info_comp_valeur WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_dossier_proposition WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_inscription_suivi WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_import_ligne WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_repf_ligne WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_eleve_lien_decision WHERE etablissement_id = $1 AND eleve_id = $2",
            "DELETE FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2",
            // Le bulletin garde sa ligne (période, version) sans contenu ni fichier.
            "UPDATE ent_bulletin SET contenu = '{}'::jsonb, storage_key = 'efface/' || id::text, document_id = NULL, motif = NULL
              WHERE etablissement_id = $1 AND eleve_id = $2 AND storage_key NOT LIKE 'efface/%'",
            "UPDATE eva_tiers_bulletin SET document_id = NULL WHERE etablissement_id = $1 AND eleve_id = $2 AND document_id IS NOT NULL",
            "DELETE FROM ent_eleve_document WHERE etablissement_id = $1 AND eleve_id = $2",
            "UPDATE ent_eleve SET photo_id = NULL, photo_key = NULL WHERE etablissement_id = $1 AND id = $2",
            "DELETE FROM ent_eleve_photo WHERE etablissement_id = $1 AND eleve_id = $2",
            "UPDATE ent_eleve_identite SET nom_naissance = 'Ancien élève', nom_usage = NULL, prenoms = ARRAY['(effacé)'],
                    rang_prenom_usuel = 1, prenom_usage = NULL, sexe = NULL, date_naissance = NULL,
                    date_naissance_precision = 'inconnue', naissance_commune_cog = NULL, naissance_commune = NULL,
                    naissance_pays_cog = NULL, naissance_lieu_etranger = NULL,
                    motif = CASE WHEN motif_code = 'autre' THEN 'effacé' END,
                    nom_ecriture_origine = NULL, prenoms_ecriture_origine = NULL
              WHERE etablissement_id = $1 AND eleve_id = $2",
            "UPDATE ent_eleve SET nom = 'Ancien élève', prenom = '(effacé)', nom_naissance = 'Ancien élève',
                    prenoms = ARRAY['(effacé)'], ine = NULL, sexe = NULL, date_naissance = NULL,
                    date_naissance_precision = 'inconnue', numero_badge = NULL, statut = 'archive', updated_at = now()
              WHERE etablissement_id = $1 AND id = $2",
            // Après l'élève : la synchronisation de l'INE et du badge peut réécrire un identifiant.
            "DELETE FROM ent_eleve_identifiant WHERE etablissement_id = $1 AND eleve_id = $2",
            "UPDATE ent_eleve_scolarisation SET motif_sortie_libre = NULL
              WHERE etablissement_id = $1 AND eleve_id = $2 AND motif_sortie_libre IS NOT NULL",
            // R-RG41 : le journal garde qui, quand et quelle action, plus aucun texte sur l'élève.
            "UPDATE ent_journal_modif SET libelle = 'Dossier anonymisé', payload = '{}'::jsonb
              WHERE etablissement_id = $1 AND eleve_id = $2",
        ],
        reste: "SELECT (SELECT count(*) FROM ent_eleve WHERE etablissement_id = $1 AND id = $2 AND nom <> 'Ancien élève')
                     + (SELECT count(*) FROM ent_eleve_identite WHERE etablissement_id = $1 AND eleve_id = $2 AND nom_naissance <> 'Ancien élève')
                     + (SELECT count(*) FROM ent_eleve_identifiant WHERE etablissement_id = $1 AND eleve_id = $2)
                     + (SELECT count(*) FROM ent_eleve_coordonnee WHERE etablissement_id = $1 AND eleve_id = $2)
                     + (SELECT count(*) FROM ent_eleve_photo WHERE etablissement_id = $1 AND eleve_id = $2)
                     + (SELECT count(*) FROM ent_eleve_document WHERE etablissement_id = $1 AND eleve_id = $2)
                     + (SELECT count(*) FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2)
                     + (SELECT count(*) FROM ent_repf_ligne WHERE etablissement_id = $1 AND eleve_id = $2)
                     + (SELECT count(*) FROM ent_bulletin WHERE etablissement_id = $1 AND eleve_id = $2 AND contenu <> '{}'::jsonb)
                     + (SELECT count(*) FROM ent_journal_modif WHERE etablissement_id = $1 AND eleve_id = $2 AND payload <> '{}'::jsonb)",
        libelle: "SELECT nom || ' ' || prenom FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
    },
];

pub(crate) fn genre(categorie: &str) -> Option<&'static Genre> {
    GENRES.iter().find(|g| g.categorie == categorie)
}

/// Un objet n'entre pas dans un lot tant que lui ou son élève est gelé ou visé par une demande de droit ouverte (R-RG19).
/// Même règle que `blocage_sort_final`, en une condition sur `cons_echeance e`.
pub(crate) const SANS_BLOCAGE: &str = "NOT EXISTS (SELECT 1 FROM cons_gel g WHERE g.etablissement_id = e.etablissement_id
         AND g.objet_type = e.objet_type AND g.objet_id = e.objet_id AND g.leve_le IS NULL)
    AND NOT (e.objet_type = 'eleve' AND public.ent_dis_eleve_gele(e.etablissement_id, e.objet_id))
    AND NOT (e.eleve_id IS NOT NULL AND public.ent_dis_eleve_gele(e.etablissement_id, e.eleve_id))
    AND NOT EXISTS (SELECT 1 FROM rgp_demande d WHERE d.etablissement_id = e.etablissement_id
         AND d.etat NOT IN ('close', 'refusee')
         AND ((d.sujet_type = e.objet_type AND d.sujet_id = e.objet_id)
              OR (d.sujet_type = 'eleve' AND d.sujet_id = e.eleve_id)
              OR EXISTS (SELECT 1 FROM rgp_demande_sujet s WHERE s.etablissement_id = d.etablissement_id
                          AND s.demande_id = d.id AND s.sujet_type = e.objet_type AND s.sujet_id = e.objet_id)))";

impl PgEnt {
    /// RGP-176, RGP-260 — recense les objets dont la durée a commencé à courir, pour les catégories validées seulement (R-RG1).
    /// Appel système. Idempotent : un objet déjà suivi garde son échéance (R-RG39), sauf rendu à l'utilité courante puis frappé d'un
    /// fait plus récent (élève revenu, puis reparti).
    pub async fn conservation_recenser(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<u64, EntDbError> {
        let mut n = 0;
        for g in GENRES {
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            // Sans utilité courante fixée, la conservation part du fait lui-même : la durée affichée est celle qui s'applique.
            let sql = format!(
                "INSERT INTO cons_echeance (id, etablissement_id, categorie_code, objet_type, objet_id, fait_generateur_le,
                                            intermediaire_le, sort_le, regle_version, eleve_id, etat)
                 SELECT gen_random_uuid(), $1, r.categorie_code, $4, f.objet_id, f.le,
                        (f.le + make_interval(months => COALESCE(r.utilite_mois, 0)))::date,
                        ((f.le + make_interval(months => COALESCE(r.utilite_mois, 0)))::date
                            + make_interval(months => r.intermediaire_mois))::date,
                        r.version, f.eleve_id, 'actif'
                   FROM cons_regle r CROSS JOIN ({}) f
                  WHERE r.etablissement_id = $1 AND r.categorie_code = $3 AND r.etat = 'validee'
                    AND (r.utilite_mois IS NOT NULL OR r.intermediaire_mois IS NOT NULL)
                 ON CONFLICT (etablissement_id, categorie_code, objet_type, objet_id) DO UPDATE
                    SET fait_generateur_le = EXCLUDED.fait_generateur_le, intermediaire_le = EXCLUDED.intermediaire_le,
                        sort_le = EXCLUDED.sort_le, regle_version = EXCLUDED.regle_version, etat = 'actif',
                        calcule_le = now(), modifie_le = now()
                  WHERE cons_echeance.etat = 'exclu' AND EXCLUDED.fait_generateur_le > cons_echeance.fait_generateur_le",
                g.faits
            );
            n += sqlx::query(&sql)
                .bind(etab)
                .bind(jour)
                .bind(g.categorie)
                .bind(g.objet_type)
                .execute(&mut *tx)
                .await
                .map_err(db)?
                .rows_affected();
            tx.commit().await?;
        }
        Ok(n)
    }

    /// Remet les échéances d'accord avec la réalité, dans le sens qui protège seulement (appel système) : voir [`realigner_tx`].
    pub async fn conservation_realigner(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let n = realigner_tx(&mut tx, etab, jour, None).await?;
        tx.commit().await?;
        Ok(n)
    }
}

/// Une échéance qui ne vaut plus : l'élève est revenu, une date a reculé, la règle validée garde plus longtemps ou autrement.
///
/// * une date recalculée **plus tardive** remplace l'ancienne ; plus courte, elle ne s'applique jamais en silence (R-RG39) ;
/// * un objet qui n'est plus au bout de son utilité perd ses dates : elles reviendront avec un nouveau fait ;
/// * dans les deux cas il quitte la conservation intermédiaire et les lots ouverts, validés compris ;
/// * un lot préparé pour un autre sort que celui de la règle d'aujourd'hui, ou sans le visa qu'elle exige, se vide.
///
/// Prend le verrou de destruction : attend la fin d'une élimination en cours, et la suivante attend.
pub(crate) async fn realigner_tx(
    c: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
    categorie: Option<&str>,
) -> Result<usize, EntDbError> {
    crate::conservation_effacement::verrouiller_destruction(&mut *c, etab).await?;
    let mut n = 0;
    for g in GENRES
        .iter()
        .filter(|g| categorie.is_none_or(|c| c == g.categorie))
    {
        let lignes: Vec<(Uuid, Uuid, String, bool, Option<NaiveDate>, Option<NaiveDate>, Option<NaiveDate>, i32, bool)> =
            sqlx::query_as(&format!(
                "WITH v AS (
                    SELECT e.id, e.objet_id, e.etat, f.objet_id IS NULL AS sorti, e.regle_version,
                           GREATEST(f.le, e.fait_generateur_le) AS fait,
                           e.intermediaire_le AS inter_av, e.sort_le AS sort_av,
                           (f.le + make_interval(months => COALESCE(r.utilite_mois, 0)))::date AS inter,
                           ((f.le + make_interval(months => COALESCE(r.utilite_mois, 0)))::date
                               + make_interval(months => r.intermediaire_mois))::date AS sort,
                           r.version,
                           e.etat = 'dans_lot' AND EXISTS (
                               SELECT 1 FROM cons_lot_objet o JOIN cons_lot l ON l.etablissement_id = $1 AND l.id = o.lot_id
                                WHERE o.etablissement_id = $1 AND o.objet_type = $4 AND o.objet_id = e.objet_id AND o.retire_le IS NULL
                                  AND l.categorie_code = $3 AND l.etat NOT IN ('execute', 'annule')
                                  AND (l.sort_final <> r.sort_final OR (r.visa_exige AND NOT l.visa_exige))) AS autre_sort
                      FROM cons_echeance e
                      JOIN cons_regle r ON r.etablissement_id = $1 AND r.categorie_code = $3 AND r.etat = 'validee'
                      LEFT JOIN ({}) f ON f.objet_id = e.objet_id
                     WHERE e.etablissement_id = $1 AND e.categorie_code = $3 AND e.objet_type = $4
                       AND e.etat IN ('actif', 'intermediaire', 'dans_lot')),
                 w AS (
                    SELECT v.*, CASE WHEN sorti OR inter_av IS NULL THEN inter ELSE GREATEST(inter, inter_av) END AS inter_ap,
                           CASE WHEN sorti OR inter_av IS NULL THEN sort
                                WHEN sort IS NULL OR sort_av IS NULL THEN NULL
                                ELSE GREATEST(sort, sort_av) END AS sort_ap
                      FROM v)
                 SELECT id, objet_id, etat, sorti, fait, inter_ap, sort_ap,
                        CASE WHEN sorti THEN regle_version ELSE version END, autre_sort
                   FROM w
                  WHERE autre_sort
                     OR (sorti AND (etat <> 'actif' OR inter_av <= $2))
                     OR (NOT sorti AND (inter_ap IS DISTINCT FROM inter_av OR sort_ap IS DISTINCT FROM sort_av))
                  ORDER BY id",
                g.faits
            ))
            .bind(etab)
            .bind(jour)
            .bind(g.categorie)
            .bind(g.objet_type)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
        for (id, objet, etat, sorti, fait, inter, sort, version, autre_sort) in lignes {
            let courant = sorti || inter.is_none_or(|d| d > jour);
            let quitte_lot =
                etat == "dans_lot" && (courant || autre_sort || sort.is_none_or(|d| d > jour));
            let motif = if sorti {
                "élève revenu, ou fait de départ disparu"
            } else if autre_sort {
                "la règle de conservation a changé"
            } else {
                "la date de fin de conservation a reculé"
            };
            if courant && etat != "actif" {
                sqlx::query(
                    "UPDATE cons_intermediaire SET rendu_le = now(), rendu_motif = $5
                      WHERE etablissement_id = $1 AND categorie_code = $2 AND objet_type = $3 AND objet_id = $4 AND rendu_le IS NULL",
                )
                .bind(etab)
                .bind(g.categorie)
                .bind(g.objet_type)
                .bind(objet)
                .bind(motif)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            if quitte_lot {
                crate::conservation_lots::retirer_des_lots_ouverts(
                    &mut *c,
                    etab,
                    Some(g.categorie),
                    g.objet_type,
                    objet,
                    None,
                    motif,
                )
                .await?;
            }
            sqlx::query(
                "UPDATE cons_echeance SET etat = $3, fait_generateur_le = COALESCE($4, fait_generateur_le), intermediaire_le = $5,
                        sort_le = $6, regle_version = $7, calcule_le = now(), modifie_le = now()
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(if courant {
                "actif"
            } else if quitte_lot {
                "intermediaire"
            } else {
                etat.as_str()
            })
            .bind(fait)
            .bind(inter)
            .bind(sort)
            .bind(version)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            n += 1;
        }
    }
    Ok(n)
}

impl PgEnt {
    /// RGP-287 — retire du stockage les fichiers des objets éliminés. Un échec garde la ligne : elle est reprise au passage suivant.
    pub async fn conservation_retirer_fichiers(&self, etab: Uuid) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, cle_objet FROM cons_fichier_a_retirer
              WHERE etablissement_id = $1 AND retire_le IS NULL ORDER BY demande_le, id LIMIT 2000",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        let mut n = 0;
        for (id, cle) in rows {
            if crate::objets::exiger_cle_de(etab, &cle).is_err() {
                continue;
            }
            if let Err(e) = self.objet_supprimer(&cle).await {
                tracing::warn!(etablissement = %etab, erreur = %e, "fichier d'un objet éliminé non retiré, repris plus tard");
                continue;
            }
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            // La clé d'un fichier peut contenir l'identifiant de l'élève : elle part avec lui.
            sqlx::query("UPDATE cons_fichier_a_retirer SET retire_le = now(), cle_objet = 'retire' WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            crate::objets::marquer_objet_supprime(&mut *tx, etab, &cle).await?;
            tx.commit().await?;
            n += 1;
        }
        Ok(n)
    }
}

/// Exécuteur des socles : ne touche jamais aux tables `cons_*` que tient l'appelant (seule la liste des fichiers à retirer lui appartient).
pub struct ExecuteurSocles {
    pool: PgPool,
    rejeu: bool,
}

/// Au moment exact d'effacer, dans la transaction qui efface : la raison de ne pas le faire, s'il y en a une. Dans le doute, on garde.
async fn encore_utile(
    c: &mut PgConnection,
    etab: Uuid,
    g: &Genre,
    objet: Uuid,
    sort_final: &str,
) -> Result<Option<&'static str>, sqlx::Error> {
    sqlx::query("SELECT set_config('lock_timeout', '15s', true)")
        .execute(&mut *c)
        .await?;
    if g.objet_type == "eleve" {
        // Sa ligne verrouillée, aucune inscription ni scolarité ne s'ajoute (leur clé étrangère attend) : celle qui était en
        // cours est validée, donc lue juste après.
        sqlx::query("SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(objet)
            .execute(&mut *c)
            .await?;
        let present: bool = sqlx::query_scalar(
            "SELECT public.cons_eleve_present($1, $2, public.ent_aujourdhui_etab($1))",
        )
        .bind(etab)
        .bind(objet)
        .fetch_one(&mut *c)
        .await?;
        if present {
            return Ok(Some("eleve_revenu"));
        }
    }
    let regle: Option<(Option<i32>, Option<i32>)> = sqlx::query_as(
        "SELECT utilite_mois, intermediaire_mois FROM cons_regle
          WHERE etablissement_id = $1 AND categorie_code = $2 AND etat = 'validee' AND sort_final = $3",
    )
    .bind(etab)
    .bind(g.categorie)
    .bind(sort_final)
    .fetch_optional(&mut *c)
    .await?;
    let Some((utilite, intermediaire)) = regle else {
        return Ok(Some("regle_changee"));
    };
    let echu: bool = sqlx::query_scalar(&format!(
        "WITH j AS MATERIALIZED (SELECT public.ent_aujourdhui_etab($1) AS jour)
         SELECT EXISTS (SELECT 1 FROM ({}) f
                         WHERE f.objet_id = $2
                           AND ((f.le + make_interval(months => COALESCE($3::int, 0)))::date + make_interval(months => $4::int))::date
                               <= (SELECT jour FROM j))",
        g.faits.replace("$2", "(SELECT jour FROM j)")
    ))
    .bind(etab)
    .bind(objet)
    .bind(utilite)
    .bind(intermediaire)
    .fetch_one(&mut *c)
    .await?;
    Ok((!echu).then_some("duree_non_atteinte"))
}

impl ExecuteurSocles {
    pub fn new(pool: PgPool) -> Self {
        Self { pool, rejeu: false }
    }

    /// Après une restauration : refait ce qui l'avait déjà été, sans revérifier l'utilité (elle l'a été au premier effacement).
    pub fn rejeu(pool: PgPool) -> Self {
        Self { pool, rejeu: true }
    }

    async fn retirer(
        &self,
        etab: Uuid,
        categorie: &str,
        sort_final: &str,
        objet_type: &str,
        objet: Uuid,
    ) -> Result<Resultat, String> {
        let g = genre(categorie)
            .filter(|g| g.objet_type == objet_type)
            .ok_or("sans_executeur")?;
        let echec = |e: sqlx::Error| {
            let code = e
                .as_database_error()
                .and_then(|d| d.code().map(|c| c.into_owned()))
                .unwrap_or_default();
            tracing::warn!(categorie, sqlstate = %code, "sort final refusé par la base");
            match code.as_str() {
                "23503" => "objet_reference".to_string(),
                "42501" => "garde_de_la_base".to_string(),
                _ => "executeur".to_string(),
            }
        };
        let mut tx = TenantTx::begin(&self.pool, etab)
            .await
            .map_err(|_| "executeur".to_string())?;
        if !self.rejeu {
            if let Some(raison) = encore_utile(&mut tx, etab, g, objet, sort_final)
                .await
                .map_err(echec)?
            {
                return Err(raison.into());
            }
        }
        let verse: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM arc_versement_objet o
                              JOIN arc_versement v ON v.etablissement_id = o.etablissement_id AND v.id = o.versement_id
                             WHERE o.etablissement_id = $1 AND o.objet_type = $2 AND o.objet_id = $3 AND v.etat = 'accuse')",
        )
        .bind(etab)
        .bind(objet_type)
        .bind(objet)
        .fetch_one(&mut *tx)
        .await
        .map_err(echec)?;
        // RGP-279 : un dossier mis à part pour les archives ne s'efface qu'après l'accusé de réception.
        let attendu: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM cons_lot_objet o
                              JOIN cons_lot l ON l.etablissement_id = o.etablissement_id AND l.id = o.lot_id
                             WHERE o.etablissement_id = $1 AND o.objet_type = $2 AND o.objet_id = $3 AND o.a_verser
                               AND o.retire_le IS NULL AND l.categorie_code = $4 AND l.etat = 'en_execution')",
        )
        .bind(etab)
        .bind(objet_type)
        .bind(objet)
        .bind(categorie)
        .fetch_one(&mut *tx)
        .await
        .map_err(echec)?;
        if attendu && !verse {
            return Err("versement_attendu".into());
        }
        // La base revérifie que l'objet appartient à un lot en exécution avant de lever ses gardes. Le second réglage laisse
        // projeter l'identité neutre sur la fiche.
        sqlx::query("SELECT set_config('ent.sort_final_objet', $1, true), set_config('ent.identite_projection', 'on', true)")
            .bind(objet.to_string())
            .execute(&mut *tx)
            .await
            .map_err(echec)?;
        for cles in g.fichiers {
            sqlx::query(&format!(
                "INSERT INTO cons_fichier_a_retirer (id, etablissement_id, cle_objet)
                 SELECT gen_random_uuid(), $1, k.cle FROM ({cles}) AS k (cle)"
            ))
            .bind(etab)
            .bind(objet)
            .execute(&mut *tx)
            .await
            .map_err(echec)?;
        }
        for sql in g.retirer {
            sqlx::query(sql)
                .bind(etab)
                .bind(objet)
                .execute(&mut *tx)
                .await
                .map_err(echec)?;
        }
        tx.commit().await.map_err(|_| "executeur".to_string())?;
        Ok(match (verse, g.sort) {
            (true, _) => Resultat::Verse,
            (false, "anonymisation") => Resultat::Anonymise,
            _ => Resultat::Detruit,
        })
    }

    async fn reste(&self, etab: Uuid, objet_type: &str, objet: Uuid) -> Result<bool, String> {
        let echec = |_: sqlx::Error| "controle".to_string();
        let mut tx = TenantTx::begin(&self.pool, etab)
            .await
            .map_err(|_| "controle".to_string())?;
        // Deux catégories partagent le type « année d'un élève » : on ne contrôle que celles réellement exécutées.
        let faites: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT l.categorie_code FROM cons_lot_objet o
               JOIN cons_lot l ON l.etablissement_id = o.etablissement_id AND l.id = o.lot_id
              WHERE o.etablissement_id = $1 AND o.objet_type = $2 AND o.objet_id = $3
                AND o.resultat IN ('detruit', 'anonymise', 'verse')",
        )
        .bind(etab)
        .bind(objet_type)
        .bind(objet)
        .fetch_all(&mut *tx)
        .await
        .map_err(echec)?;
        let mut reste = 0_i64;
        for g in GENRES
            .iter()
            .filter(|g| g.objet_type == objet_type && faites.iter().any(|c| c == g.categorie))
        {
            reste += sqlx::query(g.reste)
                .bind(etab)
                .bind(objet)
                .fetch_optional(&mut *tx)
                .await
                .map_err(echec)?
                .map_or(Ok(0), |r| r.try_get::<i64, _>(0))
                .map_err(echec)?;
        }
        tx.commit().await.map_err(|_| "controle".to_string())?;
        Ok(reste > 0)
    }
}

impl ExecuteurSortFinal for ExecuteurSocles {
    fn executer(
        &self,
        etab: Uuid,
        categorie: &str,
        sort_final: &str,
        objet_type: &str,
        objet_id: Uuid,
    ) -> PortFuture<'_, Resultat> {
        let (c, s, t) = (
            categorie.to_string(),
            sort_final.to_string(),
            objet_type.to_string(),
        );
        // Une règle « conservation définitive » ne supprime rien, même si un lot existait déjà.
        let garde = !matches!(sort_final, "destruction" | "tri");
        Box::pin(async move {
            if garde {
                return Err("conservation_definitive".into());
            }
            self.retirer(etab, &c, &s, &t, objet_id).await
        })
    }

    fn subsiste(&self, etab: Uuid, objet_type: &str, objet_id: Uuid) -> PortFuture<'_, bool> {
        let t = objet_type.to_string();
        Box::pin(async move { self.reste(etab, &t, objet_id).await })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_genre_est_au_catalogue_et_filtre_l_etablissement() {
        for g in GENRES {
            assert!(
                crate::conservation::categorie(g.categorie).is_some(),
                "{}",
                g.categorie
            );
            assert!(matches!(g.sort, "destruction" | "anonymisation"));
            for sql in g.retirer {
                assert!(
                    sql.contains("etablissement_id = $1") && sql.contains("$2"),
                    "{sql}"
                );
                assert!(
                    !sql.contains("cons_"),
                    "l'exécuteur ne touche pas aux tables de conservation : {sql}"
                );
            }
        }
    }
}
