//! Socle 26 (bourses), lot B2b : barème par campagne, cycle de l'accord, relances sur dossiers incomplets
//! (`docs/socles/26_BOURSES.md` §3 bis et §6). Migration 2523. Droit `bourses.gerer`, jugé par `b0_droit`.
//!
//! - **Barème** : montant annuel (et plafond de ressources indicatif) par campagne, cycle et échelon. Le collège compte 3 échelons,
//!   le lycée 6. Modifiable tant que la campagne est ouverte (la base le garde aussi) ; **un accord garde son propre montant** :
//!   changer le barème ne touche aucun accord passé.
//! - **Accord avec cycle** : le cycle borne l'échelon ; si le barème porte une ligne pour (cycle, échelon), le montant de l'accord
//!   doit être celui du barème. Sans cycle, l'accord reste libre (comportement des lots précédents).
//! - **Relances** : un dossier en demande ou en instruction auquel manque une pièce requise est « incomplet ». La relance prévient
//!   les responsables (et l'élève majeur) sans dire quelle pièce manque ni pourquoi ; une seule par dossier et par semaine ; jamais
//!   de relance sur un profil, seulement sur un dossier.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::bourses_b0::{AccorderDossier, DossierVue};
use crate::bourses_b2::nature_libelle;
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const DOSSIER_RELANCE: &str = "bourses.dossier_relance";
}

/// Pièces sans lesquelles un dossier en cours est dit incomplet.
pub const PIECES_REQUISES: [&str; 1] = ["avis_imposition"];

const MONTANT_MAX: i64 = 500_000;
const PLAFOND_RESSOURCES_MAX: i64 = 100_000_000;
const LIGNES_MAX: usize = 9;
const LISTE_MAX: i64 = 1000;
const RELANCES_PAR_APPEL_MAX: usize = 200;

pub fn cycle_valide(c: &str) -> bool {
    matches!(c, "college" | "lycee")
}

/// Dernier échelon du cycle : 3 au collège, 6 au lycée.
pub fn echelon_max(cycle: &str) -> i16 {
    if cycle == "college" {
        3
    } else {
        6
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LigneBareme {
    pub cycle: String,
    pub echelon: i16,
    pub montant_annuel_centimes: i64,
    /// Plafond de ressources du foyer, à titre d'aide à l'instruction : jamais les ressources d'une famille.
    #[serde(default)]
    pub plafond_ressources_centimes: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PoserBareme {
    pub lignes: Vec<LigneBareme>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BaremeVue {
    pub campagne_id: Uuid,
    pub lignes: Vec<LigneBareme>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AccorderAvecCycle {
    #[serde(flatten)]
    pub accord: AccorderDossier,
    /// `college` ou `lycee`. Absent : accord libre, sans contrôle de cycle ni de barème.
    #[serde(default)]
    pub cycle: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DossierIncompletVue {
    pub dossier_id: Uuid,
    pub eleve_id: Uuid,
    pub statut: String,
    pub pieces_manquantes: Vec<String>,
    pub pieces_manquantes_libelles: Vec<String>,
    pub relances: i64,
    pub derniere_relance: Option<DateTime<Utc>>,
    /// Vrai si une relance est partie depuis moins de sept jours.
    pub relance_recente: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct DemanderRelances {
    /// Absent : tous les dossiers incomplets de la campagne.
    #[serde(default)]
    pub dossier_ids: Option<Vec<Uuid>>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct BilanRelances {
    pub relances: i32,
    pub deja_relances_cette_semaine: i32,
    pub sans_destinataire: i32,
}

/// Contrôle d'une ligne de barème, sans accès à la base.
pub fn ligne_valide(l: &LigneBareme) -> Result<(), &'static str> {
    if !cycle_valide(&l.cycle) {
        return Err("cycle : college ou lycee");
    }
    if !(1..=echelon_max(&l.cycle)).contains(&l.echelon) {
        return Err("échelon hors du cycle (collège 1 à 3, lycée 1 à 6)");
    }
    if !(1..=MONTANT_MAX).contains(&l.montant_annuel_centimes) {
        return Err("montant annuel hors bornes (0,01 à 5 000 €)");
    }
    if l.plafond_ressources_centimes
        .is_some_and(|p| !(1..=PLAFOND_RESSOURCES_MAX).contains(&p))
    {
        return Err("plafond de ressources hors bornes");
    }
    Ok(())
}

/// Pièces requises qui ne figurent pas parmi les natures jointes.
pub fn pieces_manquantes(jointes: &[String]) -> Vec<String> {
    PIECES_REQUISES
        .iter()
        .filter(|r| !jointes.iter().any(|j| j == **r))
        .map(|r| r.to_string())
        .collect()
}

async fn campagne_a_modifier(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    campagne: Uuid,
) -> Result<bool, EntDbError> {
    let c: Option<(Option<DateTime<Utc>>,)> = sqlx::query_as(
        "SELECT close_le FROM brs_campagne WHERE etablissement_id = $1 AND id = $2 FOR SHARE",
    )
    .bind(etab)
    .bind(campagne)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(c.ok_or_else(introuvable)?.0.is_none())
}

async fn lire_bareme(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    campagne: Uuid,
) -> Result<Vec<LigneBareme>, EntDbError> {
    let rows = sqlx::query(
        "SELECT cycle, echelon, montant_annuel_centimes, plafond_ressources_centimes FROM brs_bareme
          WHERE etablissement_id = $1 AND campagne_id = $2 ORDER BY cycle, echelon",
    )
    .bind(etab)
    .bind(campagne)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|r| LigneBareme {
            cycle: r.get("cycle"),
            echelon: r.get("echelon"),
            montant_annuel_centimes: r.get("montant_annuel_centimes"),
            plafond_ressources_centimes: r.get("plafond_ressources_centimes"),
        })
        .collect())
}

impl PgEnt {
    /// Barème d'une campagne (peut être vide).
    pub async fn bourses_bareme_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
    ) -> Result<BaremeVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        campagne_a_modifier(&mut tx, etab, campagne).await?;
        let lignes = lire_bareme(&mut tx, etab, campagne).await?;
        tx.commit().await.map_err(db)?;
        Ok(BaremeVue {
            campagne_id: campagne,
            lignes,
        })
    }

    /// Pose ou met à jour des lignes du barème (les autres lignes restent). Refusé sur une campagne close.
    pub async fn bourses_bareme_poser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        cmd: PoserBareme,
    ) -> Result<BaremeVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        if cmd.lignes.is_empty() || cmd.lignes.len() > LIGNES_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "entre 1 et 9 lignes de barème",
            ));
        }
        for (i, l) in cmd.lignes.iter().enumerate() {
            ligne_valide(l).map_err(|m| refus(RefusMetier::Invalide, m))?;
            if cmd.lignes[..i]
                .iter()
                .any(|a| a.cycle == l.cycle && a.echelon == l.echelon)
            {
                return Err(refus(
                    RefusMetier::Invalide,
                    "deux lignes pour le même cycle et le même échelon",
                ));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !campagne_a_modifier(&mut tx, etab, campagne).await? {
            return Err(refus(
                RefusMetier::Conflit,
                "la campagne est close : son barème ne change plus",
            ));
        }
        for l in &cmd.lignes {
            sqlx::query(
                "INSERT INTO brs_bareme (id, etablissement_id, campagne_id, cycle, echelon, montant_annuel_centimes, plafond_ressources_centimes, pose_par)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                 ON CONFLICT (etablissement_id, campagne_id, cycle, echelon) DO UPDATE
                    SET montant_annuel_centimes = EXCLUDED.montant_annuel_centimes,
                        plafond_ressources_centimes = EXCLUDED.plafond_ressources_centimes,
                        pose_par = EXCLUDED.pose_par, modifie_le = now()",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(campagne)
            .bind(&l.cycle)
            .bind(l.echelon)
            .bind(l.montant_annuel_centimes)
            .bind(l.plafond_ressources_centimes)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let lignes = lire_bareme(&mut tx, etab, campagne).await?;
        tx.commit().await.map_err(db)?;
        Ok(BaremeVue {
            campagne_id: campagne,
            lignes,
        })
    }

    /// Accord d'un dossier, avec contrôle du cycle et du barème quand un cycle est donné.
    pub async fn bourses_dossier_accorder_cycle_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: AccorderAvecCycle,
    ) -> Result<DossierVue, EntDbError> {
        let AccorderAvecCycle { accord, cycle } = cmd;
        self.b0_droit(etab, acteur, role).await?;
        let Some(cycle) = cycle else {
            // Un barème posé s'impose : sans cycle, l'accord le contournerait.
            let pose: bool = {
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                let v = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM brs_bareme b JOIN brs_dossier d ON d.etablissement_id = b.etablissement_id AND d.campagne_id = b.campagne_id
                      WHERE b.etablissement_id = $1 AND d.id = $2)",
                )
                .bind(etab)
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                tx.commit().await.map_err(db)?;
                v
            };
            if pose {
                return Err(refus(
                    RefusMetier::Invalide,
                    "le barème de la campagne est posé : indiquez le cycle (collège ou lycée)",
                ));
            }
            return self
                .bourses_dossier_accorder_for_actor(etab, acteur, role, id, accord)
                .await;
        };
        if !cycle_valide(&cycle) {
            return Err(refus(RefusMetier::Invalide, "cycle : college ou lycee"));
        }
        if !(1..=echelon_max(&cycle)).contains(&accord.echelon) {
            return Err(refus(
                RefusMetier::Invalide,
                "échelon hors du cycle (collège 1 à 3, lycée 1 à 6)",
            ));
        }
        // Le barème se lit hors de la transaction de décision : l'accord vérifie ensuite sa propre version.
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let campagne: Uuid = sqlx::query_scalar(
            "SELECT campagne_id FROM brs_dossier WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let attendu: Option<i64> = sqlx::query_scalar(
            "SELECT montant_annuel_centimes FROM brs_bareme WHERE etablissement_id = $1 AND campagne_id = $2 AND cycle = $3 AND echelon = $4",
        )
        .bind(etab)
        .bind(campagne)
        .bind(&cycle)
        .bind(accord.echelon)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if attendu.is_some_and(|m| m != accord.montant_annuel_centimes) {
            return Err(refus(RefusMetier::Invalide, "le montant ne correspond pas au barème de la campagne pour ce cycle et cet échelon"));
        }
        if !matches!(accord.mode_versement.as_str(), "deduction" | "famille") {
            return Err(refus(
                RefusMetier::Invalide,
                "mode de versement : deduction ou famille",
            ));
        }
        if !(1..=MONTANT_MAX).contains(&accord.montant_annuel_centimes) {
            return Err(refus(RefusMetier::Invalide, "montant annuel hors bornes"));
        }
        self.b0_sans_conflit(
            etab,
            acteur,
            role,
            "SELECT eleve_id FROM brs_dossier WHERE etablissement_id = $1 AND id = $2",
            id,
        )
        .await?;
        self.b0_accord_cycle(etab, acteur, id, accord, cycle).await
    }

    /// Dossiers en demande ou en instruction auxquels manque une pièce requise (une requête pour toute la liste).
    pub async fn bourses_incomplets_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
    ) -> Result<Vec<DossierIncompletVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        campagne_a_modifier(&mut tx, etab, campagne).await?;
        let out = incomplets(&mut tx, etab, campagne).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Relance les responsables des dossiers incomplets (tous, ou ceux demandés). Une relance par dossier et par semaine.
    pub async fn bourses_relancer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        cmd: DemanderRelances,
    ) -> Result<BilanRelances, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        if cmd
            .dossier_ids
            .as_ref()
            .is_some_and(|v| v.len() > RELANCES_PAR_APPEL_MAX)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "200 dossiers au plus par envoi",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !campagne_a_modifier(&mut tx, etab, campagne).await? {
            return Err(refus(
                RefusMetier::Conflit,
                "la campagne est close : plus de relance",
            ));
        }
        let liste = incomplets(&mut tx, etab, campagne).await?;
        let mut bilan = BilanRelances {
            relances: 0,
            deja_relances_cette_semaine: 0,
            sans_destinataire: 0,
        };
        for d in liste {
            if cmd
                .dossier_ids
                .as_ref()
                .is_some_and(|ids| !ids.contains(&d.dossier_id))
            {
                continue;
            }
            if d.relance_recente {
                bilan.deja_relances_cette_semaine += 1;
                continue;
            }
            if bilan.relances as usize >= RELANCES_PAR_APPEL_MAX {
                break;
            }
            // Verrou du dossier seul : deux envois simultanés ne relancent pas deux fois (relecture après verrou).
            sqlx::query(
                "SELECT id FROM brs_dossier WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
            )
            .bind(etab)
            .bind(d.dossier_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let recente: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM brs_relance WHERE etablissement_id = $1 AND dossier_id = $2 AND cree_le > now() - interval '7 days')",
            )
            .bind(etab)
            .bind(d.dossier_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if recente {
                bilan.deja_relances_cette_semaine += 1;
                continue;
            }
            let (prenom, destinataires) =
                crate::bourses_b1::destinataires_famille(&mut tx, etab, d.eleve_id).await?;
            if destinataires.is_empty() {
                bilan.sans_destinataire += 1;
                continue;
            }
            let evt = crate::bourses_b0::b0_evenement(
                &mut tx,
                etab,
                types::DOSSIER_RELANCE,
                d.dossier_id,
                d.eleve_id,
                acteur,
            )
            .await?;
            let numero = d.relances + 1;
            let corps = format!("Le dossier de bourse de {prenom} n'est pas complet. Ouvrez « Bourses » ou contactez le secrétariat.");
            let maintenant = Utc::now();
            let nb = destinataires.len().min(20) as i32;
            for (user, lien) in destinataires {
                notifier_personne(
                    &mut tx,
                    EnvoiAPlanifier {
                        etablissement_id: etab,
                        user_id: user,
                        kind: "bourse_relance",
                        titre: "Bourse : dossier à compléter",
                        corps: &corps,
                        eleve_id: Some(d.eleve_id),
                        notification_id: None,
                        source_type: "systeme",
                        source_id: d.dossier_id,
                        cle_dedup: format!("bourse:{}:relance:{numero}", d.dossier_id),
                        droit_requis: lien.then_some("lien"),
                        regroupable: false,
                        canaux_voulus: &["email", "push"],
                    },
                    evt,
                    maintenant,
                )
                .await?;
            }
            sqlx::query("INSERT INTO brs_relance (id, etablissement_id, dossier_id, eleve_id, envoyee_par, destinataires) VALUES ($1, $2, $3, $4, $5, $6)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(d.dossier_id)
                .bind(d.eleve_id)
                .bind(acteur)
                .bind(nb)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            bilan.relances += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(bilan)
    }
}

async fn incomplets(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    campagne: Uuid,
) -> Result<Vec<DossierIncompletVue>, EntDbError> {
    let rows = sqlx::query(
        "SELECT d.id, d.eleve_id, d.statut,
                COALESCE((SELECT array_agg(DISTINCT p.nature) FROM brs_piece p
                           WHERE p.etablissement_id = d.etablissement_id AND p.dossier_id = d.id AND p.retire_le IS NULL), ARRAY[]::text[]) AS natures,
                (SELECT count(*) FROM brs_relance r WHERE r.etablissement_id = d.etablissement_id AND r.dossier_id = d.id) AS relances,
                (SELECT max(r.cree_le) FROM brs_relance r WHERE r.etablissement_id = d.etablissement_id AND r.dossier_id = d.id) AS derniere,
                EXISTS (SELECT 1 FROM brs_relance r WHERE r.etablissement_id = d.etablissement_id AND r.dossier_id = d.id
                         AND r.cree_le > now() - interval '7 days') AS recente
           FROM brs_dossier d
          WHERE d.etablissement_id = $1 AND d.campagne_id = $2 AND d.statut IN ('demande', 'instruction')
          ORDER BY d.cree_le, d.id LIMIT $3",
    )
    .bind(etab)
    .bind(campagne)
    .bind(LISTE_MAX)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .filter_map(|r| {
            let natures: Vec<String> = r.get("natures");
            let manquantes = pieces_manquantes(&natures);
            if manquantes.is_empty() {
                return None;
            }
            let libelles = manquantes
                .iter()
                .map(|m| nature_libelle(m).to_string())
                .collect();
            Some(DossierIncompletVue {
                dossier_id: r.get("id"),
                eleve_id: r.get("eleve_id"),
                statut: r.get("statut"),
                pieces_manquantes: manquantes,
                pieces_manquantes_libelles: libelles,
                relances: r.get("relances"),
                derniere_relance: r.get("derniere"),
                relance_recente: r.get("recente"),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bourses_b2::NATURES;

    fn ligne(cycle: &str, echelon: i16, montant: i64) -> LigneBareme {
        LigneBareme {
            cycle: cycle.into(),
            echelon,
            montant_annuel_centimes: montant,
            plafond_ressources_centimes: None,
        }
    }

    #[test]
    fn le_college_s_arrete_a_l_echelon_3_et_le_lycee_a_6() {
        assert_eq!(echelon_max("college"), 3);
        assert_eq!(echelon_max("lycee"), 6);
        assert!(ligne_valide(&ligne("college", 3, 12_000)).is_ok());
        assert!(ligne_valide(&ligne("college", 4, 12_000)).is_err());
        assert!(ligne_valide(&ligne("lycee", 6, 12_000)).is_ok());
        assert!(ligne_valide(&ligne("lycee", 7, 12_000)).is_err());
        assert!(ligne_valide(&ligne("lycee", 0, 12_000)).is_err());
        assert!(ligne_valide(&ligne("primaire", 1, 12_000)).is_err());
    }

    #[test]
    fn les_montants_du_bareme_ont_des_bornes() {
        assert!(ligne_valide(&ligne("lycee", 1, 0)).is_err());
        assert!(ligne_valide(&ligne("lycee", 1, 500_001)).is_err());
        assert!(ligne_valide(&ligne("lycee", 1, 500_000)).is_ok());
        let mut l = ligne("lycee", 1, 1);
        l.plafond_ressources_centimes = Some(0);
        assert!(ligne_valide(&l).is_err());
        l.plafond_ressources_centimes = Some(2_500_000);
        assert!(ligne_valide(&l).is_ok());
    }

    #[test]
    fn un_dossier_sans_avis_d_imposition_est_incomplet() {
        assert_eq!(pieces_manquantes(&[]), vec!["avis_imposition".to_string()]);
        assert_eq!(
            pieces_manquantes(&["rib".to_string()]),
            vec!["avis_imposition".to_string()]
        );
        assert!(pieces_manquantes(&["rib".to_string(), "avis_imposition".to_string()]).is_empty());
    }

    #[test]
    fn les_pieces_requises_sont_des_natures_connues() {
        for r in PIECES_REQUISES {
            assert!(NATURES.contains(&r));
        }
    }
}
