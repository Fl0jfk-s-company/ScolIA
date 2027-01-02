//! Socle 47 (pilotage), lots PI4 (suite : inscriptions, résultats, finances) et PI7 (ports de second rang). Chaque port ne rend que des
//! comptages agrégés ; `effectif_base` est toujours un nombre de **personnes ou de foyers distincts**, pour que le seuil k de la porte
//! protège des gens et non des lignes. Montants en euros. Aucun identifiant de personne ne sort d'un port.

use crate::internat_nuit::db;
use crate::pilotage_pi3::CelluleCalculee;
use crate::pilotage_pi4::PeriodeCalcul;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use uuid::Uuid;

/// Indicateurs calculés ici.
pub const INDICATEURS_PI7: &[&str] = &[
    "inscriptions.entonnoir",
    "inscriptions.desistements",
    "inscriptions.reinscription_taux",
    "resultats.mentions_conseil",
    "resultats.non_notes",
    "finances.facture",
    "finances.encaisse",
    "finances.recouvrement",
    "finances.impayes_anciennete",
    "finances.charges",
    "discipline.punitions",
    "discipline.sanctions",
    "discipline.incidents",
    "services.sorties_nombre",
    "services.sorties_participation",
    "services.internat_occupation",
    "communication.lecture_informations",
    "personnels.effectifs",
    "democratie.participation",
    "automatismes.effets",
    "automatismes.non_pertinentes",
    "services.repas_passages",
    "services.repas_gaspillage",
    "resultats.reussite_examens",
];

/// Une ligne de port : (clé de modalité, ou vide pour l'établissement ; numérateur ; dénominateur ; base ; complément).
type Ligne = (String, f64, Option<f64>, i64, Option<i64>);

/// Libellé lisible d'une modalité codée.
fn libelle(cle: &str) -> String {
    let fixe = match cle {
        "parents" => "Parents",
        "brevet" | "dnb" => "Brevet",
        "bac" => "Baccalauréat",
        "bac_general" => "Baccalauréat général",
        "bac_technologique" => "Baccalauréat technologique",
        "bac_professionnel" => "Baccalauréat professionnel",
        "personnels_enseignement" => "Personnels d'enseignement et d'éducation",
        "personnels_atss" => "Personnels administratifs, techniques, sociaux et de santé",
        "eleves_classes" => "Élèves délégués de classe",
        "membres_instance" => "Membres d'une instance",
        "libre" => "Élections libres",
        "brouillon" => "Brouillons",
        "deposee" => "Déposés",
        "en_instruction" => "En instruction",
        "incomplet" => "Incomplets",
        "liste_attente" => "Liste d'attente",
        "admis" => "Admis",
        "refuse" => "Refusés",
        "validee" => "Inscrits",
        "desistement" => "Désistements",
        "felicitations" => "Félicitations",
        "complement" => "Compliments",
        "encouragements" => "Encouragements",
        "avertissement_travail" => "Mises en garde (travail)",
        "avertissement_conduite" => "Mises en garde (conduite)",
        "especes" => "Espèces",
        "cheque" => "Chèque",
        "virement" => "Virement",
        "cb" => "Carte bancaire",
        "0_30" => "Jusqu'à 30 jours",
        "31_90" => "De 31 à 90 jours",
        "plus_90" => "Plus de 90 jours",
        "inscription_carnet" => "Mot au carnet",
        "excuse" => "Excuses",
        "devoir_supplementaire" => "Devoir supplémentaire",
        "retenue" => "Retenue",
        "exclusion_cours" => "Exclusion de cours",
        "travail_reparation" => "Travail de réparation",
        "avertissement" => "Avertissement",
        "blame" => "Blâme",
        "responsabilisation" => "Responsabilisation",
        "exclusion_classe" => "Exclusion de la classe",
        "exclusion_etablissement" => "Exclusion temporaire",
        "exclusion_service" => "Exclusion d'un service",
        "exclusion_definitive" => "Exclusion définitive",
        "exclusion_definitive_service" => "Exclusion définitive d'un service",
        "ordinaire" => "Ordinaires",
        "importante" => "Importants",
        "immediate" => "Immédiats",
        "obligatoire" => "Obligatoires",
        "facultative" => "Facultatives",
        _ => "Autre",
    };
    fixe.to_string()
}

/// Requête de port : `$1` établissement, `$2` début, `$3` fin comptée, `$4` année.
fn requete(code: &str) -> Option<&'static str> {
    Some(match code {
        "inscriptions.entonnoir" => {
            "SELECT d.statut, count(*)::float8, NULL::float8, count(*), NULL::bigint FROM ent_inscription_dossier d \
              WHERE d.etablissement_id = $1 AND (d.created_at AT TIME ZONE 'Europe/Paris')::date BETWEEN $2 AND $3 AND $4::uuid IS NOT NULL \
              GROUP BY ROLLUP (d.statut)"
        }
        "inscriptions.desistements" => {
            "SELECT NULL::text, count(*)::float8, NULL::float8, count(*), NULL::bigint FROM ent_inscription_dossier d \
              WHERE d.etablissement_id = $1 AND d.statut = 'desistement' AND (d.updated_at AT TIME ZONE 'Europe/Paris')::date BETWEEN $2 AND $3 \
                AND $4::uuid IS NOT NULL"
        }
        "inscriptions.reinscription_taux" => {
            "SELECT NULL::text, count(*) FILTER (WHERE d.statut = 'validee')::float8, count(*)::float8, count(*), \
                    count(*) FILTER (WHERE d.statut <> 'validee') FROM ent_inscription_dossier d \
              WHERE d.etablissement_id = $1 AND d.nature = 'reinscription' AND (d.created_at AT TIME ZONE 'Europe/Paris')::date BETWEEN $2 AND $3 \
                AND $4::uuid IS NOT NULL HAVING count(*) > 0"
        }
        "resultats.mentions_conseil" => {
            "SELECT d.mention, count(*)::float8, NULL::float8, count(DISTINCT d.eleve_id), NULL::bigint FROM ent_conseil_classe_dossier d \
               JOIN ent_conseil_classe c ON c.etablissement_id = d.etablissement_id AND c.id = d.conseil_id \
              WHERE d.etablissement_id = $1 AND c.jour BETWEEN $2 AND $3 AND d.mention IS NOT NULL AND d.mention <> 'aucune' AND $4::uuid IS NOT NULL \
              GROUP BY ROLLUP (d.mention)"
        }
        // L'année des résultats : à partir de la rentrée, un an (les résultats tombent jusqu'à l'été).
        "resultats.reussite_examens" => {
            "SELECT r.examen_code, count(*) FILTER (WHERE r.decision <> 'ajourne')::float8, count(*)::float8, count(DISTINCT r.eleve_id), \
                    count(DISTINCT r.eleve_id) FILTER (WHERE r.decision = 'ajourne') FROM ent_exa_resultat_officiel r \
              WHERE r.etablissement_id = $1 AND r.publie_le IS NOT NULL AND r.decision IN ('admis', 'admis_apres_second_groupe', 'ajourne') \
                AND r.date_resultat >= $2 AND r.date_resultat < ($2::date + interval '1 year') AND $3::date IS NOT NULL AND $4::uuid IS NOT NULL \
              GROUP BY ROLLUP (r.examen_code)"
        }
        "resultats.non_notes" => {
            "SELECT NULL::text, count(*) FILTER (WHERE n.statut <> 'note')::float8, count(*)::float8, count(DISTINCT n.eleve_id), \
                    count(DISTINCT n.eleve_id) FILTER (WHERE n.statut = 'note') FROM ent_note n \
              WHERE n.etablissement_id = $1 AND n.date_note BETWEEN $2 AND $3 AND n.statut <> 'dispense' AND $4::uuid IS NOT NULL HAVING count(*) > 0"
        }
        "finances.facture" => {
            "SELECT NULL::text, (sum(f.total_centimes) / 100.0)::float8, NULL::float8, count(DISTINCT f.foyer_id), NULL::bigint FROM ent_fac_facture f \
              WHERE f.etablissement_id = $1 AND f.statut <> 'brouillon' AND (f.emise_at AT TIME ZONE 'Europe/Paris')::date BETWEEN $2 AND $3 \
                AND $4::uuid IS NOT NULL HAVING count(*) > 0"
        }
        "finances.encaisse" => {
            "SELECT e.moyen, (sum(e.montant_centimes) / 100.0)::float8, NULL::float8, count(DISTINCT f.foyer_id), NULL::bigint \
               FROM ent_fac_encaissement e JOIN ent_fac_facture f ON f.etablissement_id = e.etablissement_id AND f.id = e.facture_id \
              WHERE e.etablissement_id = $1 AND (e.encaisse_at AT TIME ZONE 'Europe/Paris')::date BETWEEN $2 AND $3 AND $4::uuid IS NOT NULL \
              GROUP BY ROLLUP (e.moyen)"
        }
        // Exigible : les factures émises à date, moins les avoirs lettrés ; encaissé sur ces mêmes factures.
        "finances.recouvrement" => {
            "WITH s AS (SELECT f.foyer_id, \
                    greatest(f.total_centimes - coalesce((SELECT sum(x.montant_centimes) FROM ent_fin_lettrage x \
                        WHERE x.etablissement_id = f.etablissement_id AND x.facture_id = f.id AND x.piece = 'avoir'), 0), 0) AS du, \
                    coalesce((SELECT sum(e.montant_centimes) FROM ent_fac_encaissement e \
                        WHERE e.etablissement_id = f.etablissement_id AND e.facture_id = f.id), 0) AS paye \
               FROM ent_fac_facture f WHERE f.etablissement_id = $1 AND f.type_piece = 'facture' AND f.statut <> 'brouillon' \
                    AND (f.emise_at AT TIME ZONE 'Europe/Paris')::date <= $3 AND $2::date IS NOT NULL AND $4::uuid IS NOT NULL) \
             SELECT NULL::text, (sum(least(paye, du)) / 100.0)::float8, (sum(du) / 100.0)::float8, count(DISTINCT foyer_id), \
                    count(DISTINCT foyer_id) FILTER (WHERE paye < du) FROM s HAVING sum(du) > 0"
        }
        "finances.impayes_anciennete" => {
            "WITH s AS (SELECT f.foyer_id, ($3 - (f.emise_at AT TIME ZONE 'Europe/Paris')::date) AS age, \
                    f.total_centimes - coalesce((SELECT sum(x.montant_centimes) FROM ent_fin_lettrage x \
                        WHERE x.etablissement_id = f.etablissement_id AND x.facture_id = f.id AND x.piece = 'avoir'), 0) \
                    - coalesce((SELECT sum(e.montant_centimes) FROM ent_fac_encaissement e \
                        WHERE e.etablissement_id = f.etablissement_id AND e.facture_id = f.id), 0) AS reste \
               FROM ent_fac_facture f WHERE f.etablissement_id = $1 AND f.type_piece = 'facture' AND f.statut = 'emise' \
                    AND (f.emise_at AT TIME ZONE 'Europe/Paris')::date <= $3 AND $2::date IS NOT NULL AND $4::uuid IS NOT NULL), \
             t AS (SELECT foyer_id, reste, CASE WHEN age <= 30 THEN '0_30' WHEN age <= 90 THEN '31_90' ELSE 'plus_90' END AS tranche \
                     FROM s WHERE reste > 0) \
             SELECT tranche, (sum(reste) / 100.0)::float8, NULL::float8, count(DISTINCT foyer_id), NULL::bigint FROM t GROUP BY ROLLUP (tranche)"
        }
        // Charges des écritures validées (classe 6) : la base compte des écritures, aucune personne.
        "finances.charges" => {
            "SELECT NULL::text, (sum(l.debit_centimes - l.credit_centimes) / 100.0)::float8, NULL::float8, count(DISTINCT e.id), NULL::bigint \
               FROM ent_cg_ecriture_ligne l JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
               JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id AND c.classe = 6 \
              WHERE e.etablissement_id = $1 AND e.etat = 'validee' AND e.date_ecriture BETWEEN $2 AND $3 AND $4::uuid IS NOT NULL \
              HAVING count(*) > 0"
        }
        "discipline.punitions" => {
            "SELECT p.nature, count(*)::float8, NULL::float8, count(DISTINCT p.eleve_id), NULL::bigint FROM ent_dis_punition p \
              WHERE p.etablissement_id = $1 AND p.etat NOT IN ('annulee','levee') AND (p.donnee_le AT TIME ZONE 'Europe/Paris')::date BETWEEN $2 AND $3 \
                AND $4::uuid IS NOT NULL GROUP BY ROLLUP (p.nature)"
        }
        "discipline.sanctions" => {
            "SELECT s.categorie, count(*)::float8, NULL::float8, count(DISTINCT s.eleve_id), NULL::bigint FROM ent_dis_sanction s \
              WHERE s.etablissement_id = $1 AND s.etat IN ('prononcee','notifiee') AND s.decision_le BETWEEN $2 AND $3 AND $4::uuid IS NOT NULL \
              GROUP BY ROLLUP (s.categorie)"
        }
        // La base compte les élèves impliqués, pas les faits : dix faits d'un même élève ne passent pas le seuil.
        "discipline.incidents" => {
            "SELECT i.gravite, count(DISTINCT i.id)::float8, NULL::float8, count(DISTINCT coalesce(x.eleve_id, i.id)), NULL::bigint \
               FROM ent_dis_incident i LEFT JOIN ent_dis_implique x ON x.etablissement_id = i.etablissement_id AND x.incident_id = i.id \
                    AND x.fin_le IS NULL AND x.eleve_id IS NOT NULL \
              WHERE i.etablissement_id = $1 AND i.etat NOT IN ('classe_sans_suite','fusionne') \
                AND (i.survenu_le AT TIME ZONE 'Europe/Paris')::date BETWEEN $2 AND $3 AND $4::uuid IS NOT NULL GROUP BY ROLLUP (i.gravite)"
        }
        "services.sorties_nombre" => {
            "SELECT s.nature, count(*)::float8, NULL::float8, count(*), NULL::bigint FROM ent_sortie s \
              WHERE s.etablissement_id = $1 AND s.etat IN ('en_cours','rentree','close') AND (s.debut AT TIME ZONE 'Europe/Paris')::date BETWEEN $2 AND $3 \
                AND $4::uuid IS NOT NULL GROUP BY ROLLUP (s.nature)"
        }
        "services.sorties_participation" => {
            "WITH eff AS (SELECT DISTINCT eleve_id FROM ent_eleve_scolarisation WHERE etablissement_id = $1 AND date_entree <= $3 \
                    AND (date_sortie IS NULL OR date_sortie > $3)), \
             partis AS (SELECT DISTINCT p.eleve_id FROM ent_sortie_participant p JOIN ent_sortie s ON s.etablissement_id = p.etablissement_id AND s.id = p.sortie_id \
                    WHERE p.etablissement_id = $1 AND p.etat IN ('parti','rentre','remis','parti_seul_autorise') AND s.annee_id = $4 \
                      AND (s.debut AT TIME ZONE 'Europe/Paris')::date BETWEEN $2 AND $3) \
             SELECT NULL::text, count(x.eleve_id)::float8, count(*)::float8, count(*), count(*) - count(x.eleve_id) \
               FROM eff LEFT JOIN partis x ON x.eleve_id = eff.eleve_id HAVING count(x.eleve_id) > 0"
        }
        "services.internat_occupation" => {
            "SELECT NULL::text, count(*)::float8, NULL::float8, count(DISTINCT a.eleve_id), NULL::bigint FROM ent_internat_affectation a \
              WHERE a.etablissement_id = $1 AND a.debut <= $3 AND (a.fin IS NULL OR a.fin >= $3) AND $2::date IS NOT NULL AND $4::uuid IS NOT NULL \
              HAVING count(*) > 0"
        }
        "communication.lecture_informations" => {
            "SELECT NULL::text, count(l.user_id)::float8, count(*)::float8, count(DISTINCT d.user_id), NULL::bigint FROM ent_pub_destinataire d \
               JOIN ent_pub_publication p ON p.etablissement_id = d.etablissement_id AND p.id = d.publication_id \
               LEFT JOIN ent_pub_lecture l ON l.etablissement_id = d.etablissement_id AND l.publication_id = d.publication_id AND l.user_id = d.user_id \
              WHERE d.etablissement_id = $1 AND d.retire_le IS NULL AND p.publiee_le IS NOT NULL AND p.retiree_le IS NULL \
                AND (p.publiee_le AT TIME ZONE 'Europe/Paris')::date BETWEEN $2 AND $3 AND $4::uuid IS NOT NULL HAVING count(*) > 0"
        }
        "democratie.participation" => {
            "SELECT e.categorie, count(m.electeur_id)::float8, count(*)::float8, count(*), count(*) - count(m.electeur_id) \
               FROM ent_election e \
               JOIN ent_election_electeur el ON el.etablissement_id = e.etablissement_id AND el.election_id = e.id AND el.retire_le IS NULL \
               LEFT JOIN ent_election_emargement m ON m.etablissement_id = el.etablissement_id AND m.election_id = el.election_id AND m.electeur_id = el.id \
              WHERE e.etablissement_id = $1 AND e.etat IN ('close', 'saisie', 'ecart', 'departage_requis', 'calculee', 'proclamee') \
                AND e.date_scrutin BETWEEN $2 AND $3 AND $4::uuid IS NOT NULL GROUP BY ROLLUP (e.categorie) HAVING count(*) > 0"
        }
        // Présent : un engagement non annulé couvre la date ; sans aucun engagement saisi, la fiche créée avant la date.
        "personnels.effectifs" => {
            "SELECT NULL::text, count(*)::float8, NULL::float8, count(*), NULL::bigint FROM ent_agent a \
              WHERE a.etablissement_id = $1 AND a.fusionne_dans_agent_id IS NULL AND $2::date IS NOT NULL AND $4::uuid IS NOT NULL \
                AND (EXISTS (SELECT 1 FROM ent_agent_engagement e WHERE e.etablissement_id = a.etablissement_id AND e.agent_id = a.id \
                        AND e.annule_le IS NULL AND e.du <= $3 AND (e.au IS NULL OR e.au >= $3)) \
                  OR ((a.cree_le AT TIME ZONE 'Europe/Paris')::date <= $3 AND NOT EXISTS (SELECT 1 FROM ent_agent_engagement e \
                        WHERE e.etablissement_id = a.etablissement_id AND e.agent_id = a.id AND e.annule_le IS NULL))) \
             HAVING count(*) > 0"
        }
        "automatismes.effets" => {
            "SELECT NULL::text, count(*)::float8, NULL::float8, count(DISTINCT x.cible_id), NULL::bigint FROM ent_auto_regle_execution x \
              WHERE x.etablissement_id = $1 AND x.resultat = 'effets_produits' AND (x.cree_le AT TIME ZONE 'Europe/Paris')::date BETWEEN $2 AND $3 \
                AND $4::uuid IS NOT NULL HAVING count(*) > 0"
        }
        "automatismes.non_pertinentes" => {
            "SELECT NULL::text, count(DISTINCT r.execution_id)::float8, count(DISTINCT x.id)::float8, count(DISTINCT x.cible_id), NULL::bigint FROM ent_auto_regle_execution x \
               LEFT JOIN ent_auto_regle_retour r ON r.etablissement_id = x.etablissement_id AND r.execution_id = x.id AND r.nature = 'non_pertinente' \
              WHERE x.etablissement_id = $1 AND x.resultat = 'effets_produits' AND (x.cree_le AT TIME ZONE 'Europe/Paris')::date BETWEEN $2 AND $3 \
                AND $4::uuid IS NOT NULL HAVING count(*) > 0"
        }
        "services.repas_passages" => {
            "SELECT NULL::text, count(*)::float8, NULL::float8, count(DISTINCT p.eleve_id), NULL::bigint FROM ent_repas_passage p \
              WHERE p.etablissement_id = $1 AND NOT p.annule AND p.jour BETWEEN $2 AND $3 AND $4::uuid IS NOT NULL HAVING count(*) > 0"
        }
        // La base est le plus grand service pesé : des convives, pas des lignes de pesée.
        "services.repas_gaspillage" => {
            "WITH pese AS (SELECT activite_id, jour, sum(grammes) AS g FROM ent_repas_pesee \
                    WHERE etablissement_id = $1 AND annule_le IS NULL AND nature IN ('assiettes', 'prepare_non_servi') \
                      AND jour BETWEEN $2 AND $3 GROUP BY activite_id, jour) \
             SELECT NULL::text, round(sum(pese.g)::numeric / sum(s.servis))::float8, NULL::float8, max(s.servis)::bigint, NULL::bigint FROM pese \
               JOIN ent_repas_servi s ON s.etablissement_id = $1 AND s.activite_id = pese.activite_id AND s.jour = pese.jour AND s.servis > 0 \
              WHERE $4::uuid IS NOT NULL HAVING count(*) > 0"
        }
        _ => return None,
    })
}

impl PgEnt {
    /// Cellules d'un indicateur de ce port. Les modalités codées (axe « nature ») sont créées à la demande.
    pub(crate) async fn pilotage_port_suite(&self, etab: Uuid, code: &str, p: &PeriodeCalcul) -> Result<Vec<CelluleCalculee>, EntDbError> {
        let Some(sql) = requete(code) else {
            return Ok(Vec::new());
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(Option<String>, Option<f64>, Option<f64>, i64, Option<i64>)> =
            sqlx::query_as(sql).bind(etab).bind(p.debut).bind(p.fin).bind(p.annee).fetch_all(&mut *tx).await.map_err(db)?;
        let lignes: Vec<Ligne> = lignes
            .into_iter()
            // Rien à compter : aucune cellule, jamais un zéro inventé.
            .filter(|l| l.3 > 0)
            .map(|l| (l.0.unwrap_or_default(), l.1.unwrap_or(0.0), l.2, l.3, l.4))
            .collect();
        let mut sortie = Vec::with_capacity(lignes.len());
        for (cle, numerateur, denominateur, base, complement) in lignes {
            let modalite = if cle.is_empty() {
                None
            } else {
                let (id,): (Uuid,) = sqlx::query_as(
                    "INSERT INTO pil_modalite (id, etablissement_id, axe_code, cle_source, libelle, ordre, valide_du) \
                     VALUES ($1,$2,'nat',md5('nat:' || $3 || ':' || $4)::uuid,$5,100,DATE '2000-01-01') \
                     ON CONFLICT (etablissement_id, axe_code, cle_source) WHERE cle_source IS NOT NULL \
                     DO UPDATE SET libelle = EXCLUDED.libelle RETURNING id",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(code)
                .bind(&cle)
                .bind(libelle(&cle))
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                Some(id)
            };
            sortie.push(CelluleCalculee {
                modalite_1: modalite,
                modalite_2: None,
                numerateur,
                denominateur,
                effectif_base: base,
                effectif_complement: complement,
                incomplet: false,
                fiabilite_pct: None,
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(sortie)
    }
}
