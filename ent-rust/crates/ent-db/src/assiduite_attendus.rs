//! L'appel sait où l'élève est attendu (audit EQ002, EQ003) : stage, examen, journée en entreprise
//! ou congé d'un apprenti, sortie exceptionnelle acceptée.
//!
//! Plutôt qu'une réaction à brancher dans chaque module (et à oublier à la moindre annulation), les
//! **situations** (`ent_asd_situation`, source `socle`) sont **recalculées depuis leur source** au moment
//! du pré-remplissage de l'appel, pour les élèves et le jour concernés :
//! - ce qui est prévu est créé ou mis à jour ;
//! - ce qui ne l'est plus (épreuve annulée, convention close, demande refusée) est annulé, et
//!   les lignes pré-remplies reviennent à l'état initial ;
//! - une situation **levée à la main** (`close`, `venu`) n'est jamais recréée, et une ligne saisie à la
//!   main n'est jamais réécrite (règle du pré-remplissage).
//!
//! Les sorties et voyages n'en font pas partie : leurs situations sont tenues par des déclencheurs (migration 6931), à
//! jour avant tout appel. Les recalculer ici aussi en poserait une seconde.

use crate::service::EntDbError;
use crate::structure_etab::structure;
use crate::vie_scolaire::db;
use chrono::{NaiveDate, NaiveTime};
use sqlx::PgConnection;
use uuid::Uuid;

/// Origines gérées ici : les seules que cette synchronisation a le droit d'annuler.
const ORIGINES: [&str; 4] = [
    ORIGINE_STAGE,
    ORIGINE_EXAMEN,
    ORIGINE_SORTIE,
    ORIGINE_ALTERNANCE,
];
pub(crate) const ORIGINE_STAGE: &str = "socle_stage";
pub(crate) const ORIGINE_EXAMEN: &str = "socle_examen";
pub(crate) const ORIGINE_SORTIE: &str = "socle_demande_sortie";
/// Journée en entreprise d'un apprenti ; le congé porte le même type d'origine avec la nature `mobilite`.
pub(crate) const ORIGINE_ALTERNANCE: &str = "socle_alternance";

/// Ce que les sources prévoient pour `$3` (élèves) le jour `$2`.
const VOULU: &str = "
WITH fz AS (
    SELECT COALESCE((SELECT p.fuseau FROM ent_etablissement_parametre p WHERE p.etablissement_id = $1),
                    'Europe/Paris') AS z
),
heures AS (
    SELECT $4::time AS midi, $5::time AS apm, $6::time AS soir
),
plages AS (
    -- Épreuve écrite : de l'heure de début à l'heure de fin, temps majoré compris. Un candidat pointé absent n'est
    -- plus « en examen » ; celui qui a rendu sa copie et quitté la salle ne l'est que jusqu'à sa sortie.
    SELECT c.eleve_id, 'examen'::text AS nature, 'socle_examen'::text AS ref_type, c.id AS ref_id,
           (e.debut AT TIME ZONE fz.z) AS du,
           (LEAST(g.sortie_le, e.debut + make_interval(mins => ceil(e.duree_minutes * (1 + COALESCE((
                SELECT max(m.valeur) FROM ent_exa_mesure_application m
                  JOIN ent_exa_mesure_ref r ON r.etablissement_id = m.etablissement_id AND r.id = m.mesure_ref_id
                                           AND r.code = 'tiers_temps'
                 WHERE m.etablissement_id = c.etablissement_id AND m.candidat_id = c.id), 0)))::int)) AT TIME ZONE fz.z) AS au
      FROM fz, ent_exa_candidat c
      JOIN ent_exa_epreuve e ON e.etablissement_id = c.etablissement_id AND e.id = c.epreuve_id
      JOIN ent_exa_session x ON x.etablissement_id = e.etablissement_id AND x.id = e.session_id
      LEFT JOIN ent_exa_emargement g ON g.etablissement_id = c.etablissement_id AND g.candidat_id = c.id
     WHERE c.etablissement_id = $1 AND c.eleve_id = ANY($3) AND c.statut = 'inscrit' AND c.retire_le IS NULL
       AND e.etat = 'prevue' AND x.etat = 'planifiee' AND e.nature <> 'oral'
       AND g.statut IS DISTINCT FROM 'absent'
    UNION ALL
    -- Oral : l'heure de passage de l'élève, jamais toute la durée de l'épreuve.
    SELECT c.eleve_id, 'examen', 'socle_examen', c.id, (o.debut AT TIME ZONE fz.z), (o.fin AT TIME ZONE fz.z)
      FROM fz, ent_exa_candidat c
      JOIN ent_exa_epreuve e ON e.etablissement_id = c.etablissement_id AND e.id = c.epreuve_id
      JOIN ent_exa_session x ON x.etablissement_id = e.etablissement_id AND x.id = e.session_id
      JOIN ent_exa_oral_passage o ON o.etablissement_id = c.etablissement_id AND o.candidat_id = c.id
                                 AND o.epreuve_id = e.id AND o.etat <> 'absent'
      LEFT JOIN ent_exa_emargement g ON g.etablissement_id = c.etablissement_id AND g.candidat_id = c.id
     WHERE c.etablissement_id = $1 AND c.eleve_id = ANY($3) AND c.statut = 'inscrit' AND c.retire_le IS NULL
       AND e.etat = 'prevue' AND x.etat = 'planifiee' AND e.nature = 'oral'
       AND g.statut IS DISTINCT FROM 'absent'
),
voulu AS (
    SELECT eleve_id, nature, ref_type, ref_id,
           du::date AS debut_jour, NULLIF(du::time, TIME '00:00') AS debut_heure,
           au::date AS fin_jour, au::time AS fin_heure
      FROM plages
     WHERE du::date <= $2 AND au::date >= $2 AND au > du
    UNION ALL
    -- Convention de stage : journées entières sur ses dates.
    SELECT v.eleve_id, 'pfmp', 'socle_stage', v.id, v.debut, NULL::time, v.fin, NULL::time
      FROM ent_convention_stage v
     WHERE v.etablissement_id = $1 AND v.eleve_id = ANY($3) AND v.statut = 'declaree'
       AND v.debut <= $2 AND v.fin >= $2
    UNION ALL
    -- Stage du socle 39 : seulement avec une convention entièrement signée (R-SG1), les jours travaillés des
    -- horaires du dossier (exception du jour, sinon semaine type ; sans horaires saisis, toute la période).
    SELECT st.eleve_id, 'pfmp', 'socle_stage',
           md5('stage:' || st.id::text || ':' || $2::text)::uuid, $2, NULL::time, $2, NULL::time
      FROM ent_stage st
     WHERE st.etablissement_id = $1 AND st.eleve_id = ANY($3)
       -- Un stage interrompu ou rompu reste un stage les jours que ses arrêts ne couvrent pas.
       AND (st.etat IN ('signe', 'en_cours', 'termine', 'evalue', 'clos')
            OR (st.etat IN ('interrompu', 'rompu') AND EXISTS (SELECT 1 FROM ent_stage_arret r
                 WHERE r.etablissement_id = $1 AND r.stage_id = st.id)))
       AND NOT EXISTS (SELECT 1 FROM ent_stage_arret r
                        WHERE r.etablissement_id = $1 AND r.stage_id = st.id
                          AND r.du <= $2 AND (r.au IS NULL OR r.au >= $2))
       AND NOT EXISTS (SELECT 1 FROM ent_stage_jour_lycee y
                        WHERE y.etablissement_id = $1 AND y.stage_id = st.id AND y.jour = $2)
       -- Mobilité (ST9) : tant qu'une pièce manque et que le départ n'est pas enregistré, l'élève est attendu au lycée.
       AND NOT EXISTS (SELECT 1 FROM ent_stage_mobilite mo
                        WHERE mo.etablissement_id = $1 AND mo.stage_id = st.id AND mo.retiree_le IS NULL
                          AND mo.depart_le IS NULL
                          AND EXISTS (SELECT 1 FROM ent_stage_mobilite_manquants($1, st.id)))
       AND st.du <= $2 AND st.au >= $2
       AND EXISTS (SELECT 1 FROM ent_stage_convention k
                    WHERE k.etablissement_id = $1 AND k.stage_id = st.id AND k.etat = 'signee')
       AND CASE
             WHEN EXISTS (SELECT 1 FROM ent_stage_horaire_exception x
                           WHERE x.etablissement_id = $1 AND x.stage_id = st.id AND x.jour = $2)
             THEN EXISTS (SELECT 1 FROM ent_stage_horaire_exception x
                           WHERE x.etablissement_id = $1 AND x.stage_id = st.id AND x.jour = $2
                             AND x.debut_min IS NOT NULL)
             WHEN EXISTS (SELECT 1 FROM ent_stage_horaire_type h
                           WHERE h.etablissement_id = $1 AND h.stage_id = st.id)
             THEN EXISTS (SELECT 1 FROM ent_stage_horaire_type h
                           WHERE h.etablissement_id = $1 AND h.stage_id = st.id
                             AND h.jour_semaine = EXTRACT(ISODOW FROM $2::date))
             ELSE true
           END
    UNION ALL
    -- Sortie exceptionnelle acceptée : absence prévenue et excusée sur les heures du créneau.
    SELECT d.eleve_id, 'autorisation', 'socle_demande_sortie', d.id,
           d.jour,
           CASE d.creneau WHEN 'midi' THEN heures.midi WHEN 'soir' THEN heures.soir END,
           d.jour,
           CASE d.creneau WHEN 'matin' THEN heures.midi WHEN 'midi' THEN heures.apm END
      FROM heures, ent_sortie_demande d
     WHERE d.etablissement_id = $1 AND d.eleve_id = ANY($3) AND d.jour = $2 AND d.statut = 'acceptee'
    UNION ALL
    -- Apprenti : en entreprise ou en congé ce jour-là (exception individuelle, sinon calendrier publié).
    SELECT a.eleve_id, CASE a.lieu WHEN 'entreprise' THEN 'pfmp' ELSE 'mobilite' END, 'socle_alternance',
           md5('alternance:' || a.eleve_id::text || ':' || $2::text)::uuid, $2, NULL::time, $2, NULL::time
      FROM (
        SELECT st.eleve_id, COALESCE(
                 (SELECT ex.lieu FROM ent_alternance_exception ex
                   WHERE ex.etablissement_id = $1 AND ex.eleve_id = st.eleve_id AND ex.jour = $2),
                 (SELECT j.lieu FROM ent_groupes_eleve_jour($1, $2, st.eleve_id) g
                    JOIN ent_alternance_calendrier cal ON cal.etablissement_id = $1 AND cal.groupe_id = g.groupe_id
                                                      AND cal.publie_le IS NOT NULL
                    JOIN ent_alternance_jour j ON j.etablissement_id = cal.etablissement_id
                                              AND j.calendrier_id = cal.id AND j.jour = $2
                   ORDER BY cal.version DESC LIMIT 1)) AS lieu
          FROM ent_eleve_statut st
         WHERE st.etablissement_id = $1 AND st.eleve_id = ANY($3) AND st.statut = 'apprenti'
           AND st.du <= $2 AND (st.au IS NULL OR st.au > $2)
      ) a
     WHERE a.lieu IN ('entreprise', 'conge')
)";

/// Met les situations « socle » des élèves en accord avec leurs sources, pour le jour donné.
pub(crate) async fn synchroniser(
    tx: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
    eleves: &[Uuid],
) -> Result<(), EntDbError> {
    // Création et mise à jour : une situation annulée par le système revit, une situation levée à la
    // main reste levée. Chaque changement d'état est historisé.
    // Heures de début des créneaux de sortie, réglées par l'établissement.
    let mut heures = [NaiveTime::MIN; 3];
    for (h, cle) in heures.iter_mut().zip(["sorties.midi_debut", "sorties.apres_midi_debut", "sorties.soir_debut"]) {
        let v = structure::parametre(tx, etab, cle).await?;
        *h = NaiveTime::parse_from_str(v.as_str().unwrap_or_default(), "%H:%M")
            .map_err(|_| EntDbError::SaisieInvalide("heure de sortie illisible"))?;
    }
    let creer = format!(
        "{VOULU},
        ecrit AS (
            INSERT INTO ent_asd_situation AS s
                (id, etablissement_id, eleve_id, nature, debut_jour, debut_heure, fin_jour, fin_heure, source,
                 origine_ref_type, origine_ref_id, declarant_verifie, canal)
            SELECT gen_random_uuid(), $1, eleve_id, nature, debut_jour, debut_heure, fin_jour, fin_heure, 'socle',
                   ref_type, ref_id, true, 'systeme' FROM voulu
             -- Même ordre pour deux appels ouverts ensemble (classe et groupe) : pas d'interblocage.
             ORDER BY ref_type, ref_id
            ON CONFLICT (etablissement_id, origine_ref_type, origine_ref_id) WHERE origine_ref_id IS NOT NULL
            DO UPDATE SET nature = EXCLUDED.nature, debut_jour = EXCLUDED.debut_jour,
                          debut_heure = EXCLUDED.debut_heure, fin_jour = EXCLUDED.fin_jour,
                          fin_heure = EXCLUDED.fin_heure, etat = 'active', modifie_le = now()
              WHERE s.etat IN ('active', 'annulee')
                AND (s.etat, s.nature, s.debut_jour, s.debut_heure, s.fin_jour, s.fin_heure)
                    IS DISTINCT FROM ('active', EXCLUDED.nature, EXCLUDED.debut_jour, EXCLUDED.debut_heure,
                                      EXCLUDED.fin_jour, EXCLUDED.fin_heure)
            RETURNING s.id
        )
        INSERT INTO ent_asd_situation_version (id, etablissement_id, situation_id, etat_avant, etat_apres)
        SELECT gen_random_uuid(), $1, id, NULL, 'active' FROM ecrit"
    );
    sqlx::query(&creer)
        .bind(etab)
        .bind(jour)
        .bind(eleves)
        .bind(heures[0])
        .bind(heures[1])
        .bind(heures[2])
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    let annuler = format!(
        "{VOULU},
        ecrit AS (
            UPDATE ent_asd_situation s SET etat = 'annulee', modifie_le = now()
             WHERE s.etablissement_id = $1 AND s.eleve_id = ANY($3) AND s.etat = 'active'
               AND s.origine_ref_type = ANY($7) AND s.debut_jour <= $2 AND s.fin_jour >= $2
               AND NOT EXISTS (SELECT 1 FROM voulu v
                                WHERE v.ref_type = s.origine_ref_type AND v.ref_id = s.origine_ref_id)
            RETURNING s.id
        )
        INSERT INTO ent_asd_situation_version (id, etablissement_id, situation_id, etat_avant, etat_apres)
        SELECT gen_random_uuid(), $1, id, 'active', 'annulee' FROM ecrit"
    );
    sqlx::query(&annuler)
        .bind(etab)
        .bind(jour)
        .bind(eleves)
        .bind(heures[0])
        .bind(heures[1])
        .bind(heures[2])
        .bind(&ORIGINES[..])
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    Ok(())
}
