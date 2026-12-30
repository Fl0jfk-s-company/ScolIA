//! Socle 26 (bourses), lot B1 : lecture par la famille et par l'élève majeur (`docs/socles/26_BOURSES.md` §6, Q2 et Q5). Migration 2611.
//!
//! - Le **motif codé** remplace le texte libre côté famille : le texte libre (revenus, situation) ne sort jamais du personnel.
//! - **Qui lit** : un responsable de l'élève (lien actif avec autorité parentale ou payeur) ou l'élève lui-même s'il est majeur.
//!   Jamais le dossier d'un autre foyer. Aucun brouillon : un dossier annulé n'est pas montré (il n'a jamais été décidé pour la famille).
//! - Une requête par liste (pas de requête par ligne). Lecture seule : la famille ne dépose pas dans l'ENT à ce lot (Q2).

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::Row;
use uuid::Uuid;

use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::ref_commun::db;
use crate::sante_s1::refus;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Motifs codés admis et libellé lu par la famille.
pub const MOTIFS: [(&str, &str); 8] = [
    (
        "plafond_depasse",
        "Les ressources du foyer dépassent le plafond de la bourse",
    ),
    (
        "depot_tardif",
        "La demande a été déposée après la date limite",
    ),
    (
        "pieces_manquantes",
        "Des pièces justificatives manquent au dossier",
    ),
    (
        "hors_conditions",
        "L'élève ne remplit pas les conditions de la bourse",
    ),
    ("doublon", "Un autre dossier existe déjà pour cet élève"),
    ("changement_de_situation", "La situation du foyer a changé"),
    ("erreur_de_saisie", "Le dossier avait été saisi par erreur"),
    ("autre", "Motif communiqué par l'établissement"),
];

const MOTIF_GENERIQUE: &str = "Motif communiqué par l'établissement";

pub fn motif_code_valide(code: Option<&str>) -> Result<Option<String>, EntDbError> {
    match code.map(str::trim).filter(|c| !c.is_empty()) {
        None => Ok(None),
        Some(c) if MOTIFS.iter().any(|(k, _)| *k == c) => Ok(Some(c.to_string())),
        Some(_) => Err(refus(RefusMetier::Invalide, "motif codé inconnu")),
    }
}

pub fn motif_libelle(code: Option<&str>) -> &'static str {
    code.and_then(|c| MOTIFS.iter().find(|(k, _)| *k == c).map(|(_, l)| *l))
        .unwrap_or(MOTIF_GENERIQUE)
}

/// Statut lisible par la famille.
pub fn statut_libelle(statut: &str) -> &'static str {
    match statut {
        "demande" => "Demande enregistrée",
        "instruction" => "En cours d'examen",
        "accordee" => "Bourse accordée",
        "refusee" => "Bourse refusée",
        _ => "Dossier clos",
    }
}

/// Montant d'un trimestre : l'accord se verse en trois fois (§3 bis) ; le reliquat de centimes va au premier trimestre.
pub fn trimestres(montant_annuel_centimes: i64) -> [i64; 3] {
    let t = montant_annuel_centimes / 3;
    [montant_annuel_centimes - 2 * t, t, t]
}

#[derive(Debug, Clone, Serialize)]
pub struct DossierFamilleVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub annee_scolaire: String,
    pub campagne_libelle: String,
    pub statut: String,
    pub statut_libelle: String,
    pub echelon: Option<i16>,
    pub montant_annuel_centimes: Option<i64>,
    /// Montant des trois versements trimestriels, si le dossier est accordé.
    pub trimestres_centimes: Option<[i64; 3]>,
    pub mode_versement: Option<String>,
    /// Libellé du motif codé d'un refus (jamais le texte libre).
    pub motif_libelle: Option<String>,
    pub decide_le: Option<DateTime<Utc>>,
}

/// Prénom de l'élève et destinataires d'un message de bourse : responsables (autorité parentale ou payeur, `true` = lien) et élève
/// majeur (`false`). Une seule requête par liste.
pub(crate) async fn destinataires_famille(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<(String, Vec<(Uuid, bool)>), EntDbError> {
    let prenom: Option<(String,)> =
        sqlx::query_as("SELECT prenom FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(eleve)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
    let prenom = prenom.map(|p| p.0).unwrap_or_default();
    let destinataires: Vec<(Uuid, bool)> = sqlx::query_as(
        "SELECT user_id, true FROM (
            SELECT DISTINCT l.user_id FROM ent_eleve_lien_sollicitable l
             WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.user_id IS NOT NULL AND (l.est_payeur OR l.autorite_parentale)) r
         UNION
         SELECT ec.user_id, false FROM ent_eleve_compte ec JOIN ent_eleve m ON m.etablissement_id = ec.etablissement_id AND m.id = ec.eleve_id
          WHERE ec.etablissement_id = $1 AND ec.eleve_id = $2
            AND ent_eleve_est_majeur(m.date_naissance, m.date_naissance_precision, m.date_naissance_statut, ent_aujourdhui())",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok((prenom, destinataires))
}

/// Avis de décision aux responsables de l'élève et à l'élève majeur : **aucun montant ni motif** dans le texte (il est lu dans
/// l'ENT, derrière les droits). Idempotent par événement. Appelée dans la transaction de la décision.
pub(crate) async fn notifier_decision(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    dossier: Uuid,
    eleve: Uuid,
    evenement: Uuid,
    accord: bool,
) -> Result<(), EntDbError> {
    let (prenom, destinataires) = destinataires_famille(conn, etab, eleve).await?;
    let titre = if accord {
        "Bourse : décision"
    } else {
        "Bourse : réponse à la demande"
    };
    let corps = format!("La décision sur la demande de bourse de {prenom} est disponible. Ouvrez « Bourses » pour la lire.");
    let maintenant = Utc::now();
    for (user, lien) in destinataires {
        notifier_personne(
            conn,
            EnvoiAPlanifier {
                etablissement_id: etab,
                user_id: user,
                kind: "bourse_decision",
                titre,
                corps: &corps,
                eleve_id: Some(eleve),
                notification_id: None,
                source_type: "systeme",
                source_id: dossier,
                cle_dedup: format!("bourse:{dossier}:decision"),
                droit_requis: lien.then_some("lien"),
                regroupable: false,
                canaux_voulus: &["email", "push"],
            },
            evenement,
            maintenant,
        )
        .await?;
    }
    Ok(())
}

impl PgEnt {
    /// Dossiers de bourse des élèves dont la personne connectée est responsable, ou d'elle-même si elle est élève majeure.
    pub async fn bourses_mes_dossiers_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<DossierFamilleVue>, EntDbError> {
        if !matches!(
            ent_auth::Role::parse(role),
            Some(ent_auth::Role::Parent | ent_auth::Role::Eleve)
        ) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT d.id, d.eleve_id, e.nom, e.prenom, c.annee_scolaire, c.libelle, d.statut, CASE WHEN v.oui THEN d.echelon END AS echelon,
                    CASE WHEN v.oui THEN d.montant_annuel_centimes END AS montant_annuel_centimes,
                    -- Le motif dit les ressources du payeur : il suit les montants, comme le mode de versement.
                    CASE WHEN v.oui THEN d.mode_versement END AS mode_versement,
                    CASE WHEN v.oui THEN d.motif_code END AS motif_code, d.decide_le
               FROM brs_dossier d
               JOIN brs_campagne c ON c.etablissement_id = d.etablissement_id AND c.id = d.campagne_id
               JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
              -- L'échelon dit le niveau de ressources du payeur : il suit les montants.
              CROSS JOIN LATERAL (SELECT ent_brs_montants_visibles(d.etablissement_id, d.eleve_id, $2) AS oui) v
              WHERE d.etablissement_id = $1 AND d.statut <> 'annulee'
                AND (EXISTS (SELECT 1 FROM ent_eleve_lien_actif l
                              WHERE l.etablissement_id = d.etablissement_id AND l.eleve_id = d.eleve_id AND l.user_id = $2
                                AND (l.est_payeur OR EXISTS (SELECT 1 FROM ent_eleve_lien_famille t
                                                                WHERE t.etablissement_id = l.etablissement_id AND t.id = l.id
                                                                  AND t.autorite_parentale)))
                     OR EXISTS (SELECT 1 FROM ent_eleve_compte ec
                                  JOIN ent_eleve m ON m.etablissement_id = ec.etablissement_id AND m.id = ec.eleve_id
                                 WHERE ec.etablissement_id = d.etablissement_id AND ec.eleve_id = d.eleve_id AND ec.user_id = $2
                                   AND ent_eleve_est_majeur(m.date_naissance, m.date_naissance_precision, m.date_naissance_statut, ent_aujourdhui())))
              ORDER BY c.annee_scolaire DESC, e.nom, e.prenom, d.id
              LIMIT 200",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let statut: String = r.get("statut");
                let montant: Option<i64> = r.get("montant_annuel_centimes");
                let code: Option<String> = r.get("motif_code");
                DossierFamilleVue {
                    id: r.get("id"),
                    eleve_id: r.get("eleve_id"),
                    eleve_nom: r.get("nom"),
                    eleve_prenom: r.get("prenom"),
                    annee_scolaire: r.get("annee_scolaire"),
                    campagne_libelle: r.get("libelle"),
                    statut_libelle: statut_libelle(&statut).to_string(),
                    echelon: r.get("echelon"),
                    trimestres_centimes: montant.map(trimestres),
                    montant_annuel_centimes: montant,
                    mode_versement: r.get("mode_versement"),
                    motif_libelle: (statut == "refusee")
                        .then(|| motif_libelle(code.as_deref()).to_string()),
                    decide_le: r.get("decide_le"),
                    statut,
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_motifs_codes_sont_fermes_et_ont_un_libelle() {
        assert!(motif_code_valide(Some("plafond_depasse"))
            .unwrap()
            .is_some());
        assert!(motif_code_valide(Some("  ")).unwrap().is_none());
        assert!(motif_code_valide(None).unwrap().is_none());
        assert!(motif_code_valide(Some("revenus 40000")).is_err());
        assert_eq!(motif_libelle(None), MOTIF_GENERIQUE);
        assert_eq!(motif_libelle(Some("inconnu")), MOTIF_GENERIQUE);
        assert!(MOTIFS.iter().all(|(k, l)| !k.is_empty() && !l.is_empty()));
    }

    #[test]
    fn l_accord_se_repartit_en_trois_versements_sans_perdre_un_centime() {
        for m in [1, 2, 3, 45_000, 45_001, 45_002, 500_000] {
            let t = trimestres(m);
            assert_eq!(t.iter().sum::<i64>(), m);
            assert!(t[0] >= t[1] && t[1] == t[2]);
        }
    }

    #[test]
    fn les_statuts_ont_un_libelle_pour_la_famille() {
        assert_eq!(statut_libelle("accordee"), "Bourse accordée");
        assert_eq!(statut_libelle("annulee"), "Dossier clos");
    }
}
