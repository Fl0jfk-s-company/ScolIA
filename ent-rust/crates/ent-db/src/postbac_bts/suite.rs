//! PBA3-b : crédits et attestation descriptive (D643-34), contrôles des stages, pondération 1,25, tableau de bord, « Mon BTS »,
//! dépôt des pièces, réglage d'échéance. Conception §5.4 à §5.6 et §6.

use super::*;
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::outbox::Publier;
use ent_auth::Role;
use ent_events::{AggregateKind, MetierEventDraft};
use ent_pdf::piece::{desarmer_pdf, images_en_pdf};
use std::collections::HashMap;

/// Réglage par établissement : alerte d'échéance d'une habilitation (S-5119).
pub const CLE_ALERTE_HABILITATION: &str = "postbac.bts_alerte_habilitation_jours";
pub const ALERTE_HABILITATION_DEFAUT: i64 = 180;
/// Taille maximale d'une pièce déposée (arrêté, relevé, dérogation, preuve).
pub const PIECE_MAX_OCTETS: usize = 5 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct CreditPropose {
    pub epreuve_id: Uuid,
    pub epreuve_code: String,
    pub unite_code: String,
    pub libelle: String,
    pub coefficient_centiemes: i32,
    pub credits: i16,
    pub facultative: bool,
    /// Dernière décision (None : rien n'a été décidé).
    pub acquis: Option<bool>,
    pub fondement: Option<String>,
    /// Proposition tirée d'une preuve (bénéfice sur relevé officiel). Jamais d'une note de CCF.
    pub propose_fondement: Option<String>,
    /// Un bénéfice de note encore valable couvre cette épreuve.
    #[serde(skip)]
    pub benefice_valide: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LigneCredit {
    pub epreuve_id: Uuid,
    pub acquis: bool,
    pub fondement: String,
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DecisionCredits {
    pub referentiel_id: Uuid,
    #[serde(default)]
    pub preuve_objet_id: Option<Uuid>,
    pub lignes: Vec<LigneCredit>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DiplomeObtenu {
    pub referentiel_id: Uuid,
    #[serde(default)]
    pub preuve_objet_id: Option<Uuid>,
    /// Référence de la décision du jury quand aucune pièce n'est jointe.
    #[serde(default)]
    pub reference: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleAttestationBts {
    pub referentiel_id: Uuid,
    pub conseil_consulte_le: NaiveDate,
    #[serde(default)]
    pub conseil_classe_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AttestationVue {
    pub id: Uuid,
    pub referentiel_id: Uuid,
    pub specialite_code: String,
    pub conseil_consulte_le: NaiveDate,
    pub total_credits: i16,
    pub delivree_le: DateTime<Utc>,
    /// Une attestation plus récente la remplace.
    pub remplacee: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct StageControleLigne {
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub voie: String,
    pub annee_formation: i16,
    pub jours: i64,
    /// Semaines planifiées (jours ouvrés / 5), en dixièmes.
    pub semaines_dixiemes: i64,
    pub minimum_semaines: Option<i16>,
    pub sous_minimum: bool,
    pub gratification: bool,
    pub plafond: bool,
    /// Apprenti : la période en entreprise tient lieu de stage.
    pub sans_objet: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PonderationLigne {
    pub agent_id: Uuid,
    pub agent_nom: String,
    pub heures_centiemes: i64,
    pub ponderees_centiemes: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PonderationVue {
    pub coefficient_centiemes: i64,
    pub source: String,
    pub lignes: Vec<PonderationLigne>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct TableauBts {
    pub referentiels_brouillon: i64,
    pub candidats_actifs: i64,
    pub candidats_sans_mode: i64,
    pub ccf_a_30_jours: i64,
    pub habilitations_a_echeance: i64,
    pub benefices_non_decides: i64,
    pub attestations_a_delivrer: i64,
    pub stages_sous_minimum: i64,
    pub alerte_habilitation_jours: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonModeBts {
    pub epreuve_code: String,
    pub libelle: String,
    pub coefficient_centiemes: i32,
    pub mode: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonCcfBts {
    pub libelle: String,
    pub prevue_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonCreditBts {
    pub unite_code: String,
    pub libelle: String,
    pub credits: i16,
    pub acquis: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonStageBts {
    pub libelle: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonBts {
    pub candidat_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub specialite: String,
    pub session: i16,
    pub voie: String,
    pub forme: String,
    pub modes: Vec<MonModeBts>,
    pub ccf_a_venir: Vec<MonCcfBts>,
    pub benefices: Vec<BeneficeVue>,
    pub credits: Vec<MonCreditBts>,
    pub total_credits: i64,
    pub attestations: Vec<AttestationVue>,
    pub stages: Vec<MonStageBts>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DepotPiece {
    pub nom: String,
    pub mime_type: String,
    pub contenu_base64: String,
}

fn texte_court(t: Option<&str>) -> Option<String> {
    t.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(300).collect())
}

/// Événement d'outbox dans la transaction du fait ; identifiants seulement (E14).
pub(super) async fn bts_evt(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    type_name: &str,
    id: Uuid,
    eleve: Option<Uuid>,
    acteur: Uuid,
) -> Result<Uuid, EntDbError> {
    let e = conn
        .publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: type_name.to_string(),
            aggregate: AggregateKind::Scolarite,
            aggregate_id: id,
            eleve_id: eleve,
            payload: serde_json::json!({ "id": id }),
            actor_user_id: Some(acteur.to_string()),
        })
        .await?;
    Ok(e.id)
}

/// Avis à l'étudiant et, s'il est mineur, à ses titulaires de l'autorité parentale. Texte sans note ni résultat.
pub(super) async fn bts_notifier(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    eleve: Uuid,
    evenement: Uuid,
    titre: &str,
    corps: &str,
) -> Result<(), EntDbError> {
    // Le compte de l'étudiant n'a aucun lien de famille : pas de droit à exiger pour lui.
    let destinataires: Vec<(Uuid, bool)> = sqlx::query_as(
        "SELECT ec.user_id, false FROM ent_eleve_compte ec WHERE ec.etablissement_id = $1 AND ec.eleve_id = $2
         UNION
         SELECT l.user_id, true FROM ent_eleve_lien_rubrique l
           JOIN ent_eleve m ON m.etablissement_id = l.etablissement_id AND m.id = l.eleve_id
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.user_id IS NOT NULL AND l.autorite_parentale AND l.rubrique = 'notes'
            AND NOT ent_eleve_est_majeur(m.date_naissance, m.date_naissance_precision, m.date_naissance_statut, ent_aujourdhui_etab($1))",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let maintenant = Utc::now();
    for (user, famille) in destinataires {
        notifier_personne(
            conn,
            EnvoiAPlanifier {
                etablissement_id: etab,
                user_id: user,
                kind: "postbac_bts",
                titre,
                corps,
                eleve_id: Some(eleve),
                notification_id: None,
                source_type: "systeme",
                source_id: eleve,
                cle_dedup: format!("bts:{evenement}"),
                droit_requis: famille.then_some("peut_voir_notes"),
                regroupable: true,
                canaux_voulus: &["email", "push"],
            },
            evenement,
            maintenant,
        )
        .await?;
    }
    Ok(())
}

async fn credits_lignes(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    eleve: Uuid,
    referentiel: Uuid,
) -> Result<Vec<CreditPropose>, EntDbError> {
    let rows = sqlx::query(
        "SELECT e.id, e.code, e.unite_code, e.libelle, (e.coefficient * 100)::int4 AS coef, e.credits, e.facultative,
                d.acquis, d.fondement,
                EXISTS (SELECT 1 FROM ent_bts_benefice b JOIN ent_bts_referentiel r ON r.etablissement_id = e.etablissement_id AND r.id = e.referentiel_id
                         WHERE b.etablissement_id = e.etablissement_id AND b.eleve_id = $2 AND b.renonce_le IS NULL
                           AND b.specialite_code = r.specialite_code AND b.epreuve_code = e.code
                           AND b.valable_jusqu_session >= (SELECT min(k.session) FROM ent_bts_candidat k
                                 WHERE k.etablissement_id = e.etablissement_id AND k.eleve_id = $2 AND k.referentiel_id = e.referentiel_id AND k.etat = 'actif')) AS benefice
           FROM ent_bts_epreuve e
           LEFT JOIN LATERAL (SELECT c.acquis, c.fondement FROM ent_bts_credit c
                 WHERE c.etablissement_id = e.etablissement_id AND c.eleve_id = $2 AND c.epreuve_id = e.id
                 ORDER BY c.version DESC LIMIT 1) d ON true
          WHERE e.etablissement_id = $1 AND e.referentiel_id = $3 ORDER BY e.ordre, e.code",
    )
    .bind(etab)
    .bind(eleve)
    .bind(referentiel)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(rows
        .iter()
        .map(|r| {
            let acquis: Option<bool> = r.get("acquis");
            let facultative: bool = r.get("facultative");
            CreditPropose {
                epreuve_id: r.get("id"),
                epreuve_code: r.get("code"),
                unite_code: r.get("unite_code"),
                libelle: r.get("libelle"),
                coefficient_centiemes: r.get("coef"),
                credits: r.get("credits"),
                facultative,
                benefice_valide: r.get("benefice"),
                propose_fondement: (acquis != Some(true)
                    && !facultative
                    && r.get::<bool, _>("benefice"))
                .then(|| "benefice".to_string()),
                acquis,
                fondement: r.get("fondement"),
            }
        })
        .collect())
}

/// Enfants mineurs dont le titulaire peut lire les résultats : autorité parentale et rubrique « notes » ouverte.
async fn bts_enfants_lisibles(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT DISTINCT l.eleve_id FROM ent_eleve_lien_rubrique l
           JOIN ent_eleve m ON m.etablissement_id = l.etablissement_id AND m.id = l.eleve_id
          WHERE l.etablissement_id = $1 AND l.user_id = $2 AND l.rubrique = 'notes' AND l.autorite_parentale
            AND NOT ent_eleve_est_majeur(m.date_naissance, m.date_naissance_precision, m.date_naissance_statut, ent_aujourdhui_etab($1))",
    )
    .bind(etab)
    .bind(user)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Attestations d'un étudiant, la plus récente d'abord.
async fn attestations_de(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<Vec<AttestationVue>, EntDbError> {
    let rows = sqlx::query(
        "SELECT a.id, a.referentiel_id, r.specialite_code, a.conseil_consulte_le, a.total_credits, a.delivree_le,
                EXISTS (SELECT 1 FROM ent_bts_attestation n WHERE n.etablissement_id = a.etablissement_id AND n.remplace_id = a.id)
                OR EXISTS (SELECT 1 FROM ent_bts_attestation_ligne l
                            WHERE l.etablissement_id = a.etablissement_id AND l.attestation_id = a.id
                              AND NOT (SELECT c.acquis FROM ent_bts_credit c WHERE c.etablissement_id = a.etablissement_id AND c.eleve_id = a.eleve_id
                                          AND c.epreuve_id = l.epreuve_id ORDER BY c.version DESC LIMIT 1)) AS remplacee
           FROM ent_bts_attestation a JOIN ent_bts_referentiel r ON r.etablissement_id = a.etablissement_id AND r.id = a.referentiel_id
          WHERE a.etablissement_id = $1 AND a.eleve_id = $2 ORDER BY a.delivree_le DESC, a.id",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(rows
        .iter()
        .map(|r| AttestationVue {
            id: r.get("id"),
            referentiel_id: r.get("referentiel_id"),
            specialite_code: r.get("specialite_code"),
            conseil_consulte_le: r.get("conseil_consulte_le"),
            total_credits: r.get("total_credits"),
            delivree_le: r.get("delivree_le"),
            remplacee: r.get("remplacee"),
        })
        .collect())
}

fn jours_ouvres(du: NaiveDate, au: NaiveDate) -> i64 {
    use chrono::Datelike;
    du.iter_days()
        .take_while(|j| *j <= au)
        .filter(|j| j.weekday().number_from_monday() <= 5)
        .count() as i64
}

/// Jours ouvrés couverts par des périodes triées par début : un jour commun à deux périodes ne compte qu'une fois.
fn jours_couverts(periodes: impl Iterator<Item = (NaiveDate, NaiveDate)>) -> i64 {
    let mut jours = 0;
    let mut couvert: Option<NaiveDate> = None;
    for (du, au) in periodes {
        let debut = couvert.map_or(du, |f| du.max(f.succ_opt().unwrap_or(f)));
        if debut <= au {
            jours += jours_ouvres(debut, au);
            couvert = Some(au);
        }
    }
    jours
}

/// Contrôle des stages des candidats rattachés à une classe BTS (lecture seule).
async fn stages_classe(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    classe_bts: Uuid,
    jour: NaiveDate,
) -> Result<Vec<StageControleLigne>, EntDbError> {
    let c = sqlx::query("SELECT classe_id, annee_id, referentiel_id, annee_formation FROM ent_bts_classe WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(classe_bts)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
    let (classe, annee, referentiel, annee_formation): (Uuid, Uuid, Uuid, i16) = (
        c.get("classe_id"),
        c.get("annee_id"),
        c.get("referentiel_id"),
        c.get("annee_formation"),
    );
    let exigences: Vec<(String, Option<i16>, i16)> = sqlx::query_as(
        "SELECT voie, annee_formation, semaines_min FROM ent_bts_stage_exigence WHERE etablissement_id = $1 AND referentiel_id = $2",
    )
    .bind(etab)
    .bind(referentiel)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let candidats: Vec<(Uuid, String, String, bool)> = sqlx::query_as(
        "SELECT k.eleve_id, e.nom || ' ' || e.prenom, k.voie,
                EXISTS (SELECT 1 FROM ent_eleve_statut s WHERE s.etablissement_id = $1 AND s.eleve_id = k.eleve_id
                          AND s.statut = 'apprenti' AND s.du <= $4 AND (s.au IS NULL OR s.au > $4))
           FROM ent_bts_candidat k JOIN ent_eleve e ON e.etablissement_id = k.etablissement_id AND e.id = k.eleve_id
          WHERE k.etablissement_id = $1 AND k.referentiel_id = $2 AND k.etat = 'actif'
            AND EXISTS (SELECT 1 FROM ent_affectation a WHERE a.etablissement_id = $1 AND a.eleve_id = k.eleve_id AND a.classe_id = $3
                          AND a.date_debut <= $4 AND (a.date_fin IS NULL OR a.date_fin >= $4))
          ORDER BY 2",
    )
    .bind(etab)
    .bind(referentiel)
    .bind(classe)
    .bind(jour)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut out = Vec::new();
    for (eleve, nom, voie, apprenti) in candidats {
        let famille = if voie == "formation_continue" {
            "formation_continue"
        } else {
            "scolaire"
        };
        let par_annee = exigences
            .iter()
            .find(|(v, a, _)| v == famille && *a == Some(annee_formation));
        // Sans année, l'exigence porte sur toute la formation : on compte les deux années et on ne juge qu'en deuxième.
        let total = exigences
            .iter()
            .find(|(v, a, _)| v == famille && a.is_none())
            .filter(|_| par_annee.is_none());
        let periodes: Vec<(NaiveDate, NaiveDate, bool)> = sqlx::query_as(
            "SELECT DISTINCT p.du, p.au, p.annee_id = $2 FROM ent_stage_periode p
               JOIN ent_stage_periode_public x ON x.etablissement_id = p.etablissement_id AND x.periode_id = p.id
              WHERE p.etablissement_id = $1 AND ($5 OR p.annee_id = $2) AND p.dispositif_code = 'stage_sts'
                AND (x.eleve_id = $3 OR x.classe_id = $4
                     OR ($5 AND x.classe_id IN (SELECT a.classe_id FROM ent_affectation a WHERE a.etablissement_id = $1 AND a.eleve_id = $3 AND a.date_debut <= p.au AND (a.date_fin IS NULL OR a.date_fin >= p.du)))
                     OR x.groupe_id IN (SELECT g.groupe_id FROM ent_affectation g WHERE g.etablissement_id = $1 AND g.eleve_id = $3 AND g.groupe_id IS NOT NULL
                                          AND g.date_debut <= p.au AND (g.date_fin IS NULL OR g.date_fin >= p.du)))
              ORDER BY p.du",
        )
        .bind(etab)
        .bind(annee)
        .bind(eleve)
        .bind(classe)
        .bind(total.is_some())
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let jours = jours_couverts(periodes.iter().map(|(du, au, _)| (*du, *au)));
        let jours_annee = jours_couverts(
            periodes
                .iter()
                .filter(|p| p.2)
                .map(|(du, au, _)| (*du, *au)),
        );
        let sans_objet = apprenti || voie == "apprentissage";
        let minimum = if sans_objet || matches!(voie.as_str(), "distance" | "individuel") {
            None
        } else {
            par_annee
                .or(total.filter(|_| annee_formation == 2))
                .map(|(_, _, m)| *m)
        };
        let dixiemes = jours * 2;
        out.push(StageControleLigne {
            eleve_id: eleve,
            eleve_nom: nom,
            voie,
            annee_formation,
            jours,
            semaines_dixiemes: dixiemes,
            minimum_semaines: minimum,
            sous_minimum: minimum.is_some_and(|m| dixiemes < i64::from(m) * 10),
            gratification: !sans_objet && jours_annee > 44,
            plafond: !sans_objet && jours_annee > 132,
            sans_objet,
        });
    }
    Ok(out)
}

impl PgEnt {
    async fn bts_credits_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::PostbacCredits)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Lecture ouverte à la coordination ou à la direction des crédits.
    pub(crate) async fn bts_lecture_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::PostbacBts)
            .await?
        {
            return Ok(());
        }
        self.bts_credits_exiger(etab, acteur, role).await
    }

    /// Proposition de crédits d'un étudiant (PBA-111). Jamais tirée d'une note de CCF.
    pub async fn bts_credits_proposition(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        referentiel: Uuid,
    ) -> Result<Vec<CreditPropose>, EntDbError> {
        self.bts_credits_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = credits_lignes(&mut tx, etab, eleve, referentiel).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    async fn credits_ecrire(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        acteur: Uuid,
        eleve: Uuid,
        referentiel: Uuid,
        preuve: Option<Uuid>,
        lignes: &[LigneCredit],
    ) -> Result<usize, EntDbError> {
        let candidat: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_bts_candidat WHERE etablissement_id = $1 AND eleve_id = $2 AND referentiel_id = $3)")
            .bind(etab)
            .bind(eleve)
            .bind(referentiel)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
        if !candidat {
            return Err(refus("cet étudiant n'est pas candidat sur ce référentiel"));
        }
        // Sérialise les versions d'un même étudiant.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text || 'bts_credit' || $2::text, 0))")
            .bind(etab)
            .bind(eleve)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        let actuels = credits_lignes(conn, etab, eleve, referentiel).await?;
        let mut n = 0;
        for l in lignes {
            let a = actuels
                .iter()
                .find(|a| a.epreuve_id == l.epreuve_id)
                .ok_or_else(|| refus("épreuve d'un autre référentiel"))?;
            let motif = texte_court(l.motif.as_deref());
            if l.fondement == "retrait" && motif.is_none() {
                return Err(refus("un retrait de crédits demande un motif"));
            }
            if l.acquis != (l.fondement != "retrait") {
                return Err(refus("fondement incohérent avec la décision"));
            }
            if l.fondement == "benefice" && !a.benefice_valide {
                return Err(refus("aucun bénéfice de note valable pour cette épreuve"));
            }
            // Rien à écrire si la décision est déjà la même.
            if a.acquis == Some(l.acquis) && a.fondement.as_deref() == Some(l.fondement.as_str()) {
                continue;
            }
            sqlx::query(
                "INSERT INTO ent_bts_credit (id, etablissement_id, eleve_id, referentiel_id, epreuve_id, version, acquis, credits, fondement, preuve_objet_id, motif, decide_par)
                 VALUES ($1,$2,$3,$4,$5,(SELECT COALESCE(MAX(version), 0) + 1 FROM ent_bts_credit WHERE etablissement_id = $2 AND eleve_id = $3 AND epreuve_id = $5),$6,$7,$8,$9,$10,$11)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(eleve)
            .bind(referentiel)
            .bind(l.epreuve_id)
            .bind(l.acquis)
            .bind(if l.acquis { a.credits } else { 0 })
            .bind(&l.fondement)
            .bind(preuve)
            .bind(motif)
            .bind(acteur)
            .execute(&mut *conn)
            .await
            .map_err(erreur_bts)?;
            n += 1;
        }
        Ok(n)
    }

    /// Décision de crédits (chef d'établissement ou délégué) : versions en ajout seul, valeur copiée du référentiel.
    pub async fn bts_credits_decider(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        d: &DecisionCredits,
    ) -> Result<usize, EntDbError> {
        self.bts_credits_exiger(etab, acteur, role).await?;
        if d.lignes.is_empty() || d.lignes.len() > 60 {
            return Err(refus("aucune épreuve à décider"));
        }
        if d.lignes.iter().any(|l| l.fondement == "diplome") {
            return Err(refus(
                "le diplôme s'attribue par l'action « diplôme obtenu »",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = Self::credits_ecrire(
            &mut tx,
            etab,
            acteur,
            eleve,
            d.referentiel_id,
            d.preuve_objet_id,
            &d.lignes,
        )
        .await?;
        if n > 0 {
            bts_evt(
                &mut tx,
                etab,
                "postbac.credits_attribues",
                eleve,
                Some(eleve),
                acteur,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Diplôme obtenu : les 120 crédits (toutes les épreuves obligatoires) d'un coup, sur preuve.
    pub async fn bts_credits_diplome(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        d: &DiplomeObtenu,
    ) -> Result<usize, EntDbError> {
        self.bts_credits_exiger(etab, acteur, role).await?;
        let reference = texte_court(d.reference.as_deref());
        if d.preuve_objet_id.is_none() && reference.is_none() {
            return Err(refus(
                "joignez le relevé ou indiquez la référence de la décision du jury",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<LigneCredit> = credits_lignes(&mut tx, etab, eleve, d.referentiel_id)
            .await?
            .into_iter()
            .filter(|c| !c.facultative)
            .map(|c| LigneCredit {
                epreuve_id: c.epreuve_id,
                acquis: true,
                fondement: "diplome".to_string(),
                motif: reference.clone(),
            })
            .collect();
        let n = Self::credits_ecrire(
            &mut tx,
            etab,
            acteur,
            eleve,
            d.referentiel_id,
            d.preuve_objet_id,
            &lignes,
        )
        .await?;
        if n > 0 {
            bts_evt(
                &mut tx,
                etab,
                "postbac.credits_attribues",
                eleve,
                Some(eleve),
                acteur,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Délivre l'attestation descriptive (D643-34) : unités validées seulement, figée, PDF empreinté ; remplace la précédente.
    pub async fn bts_attestation_delivrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        n: &NouvelleAttestationBts,
        jour: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        self.bts_credits_exiger(etab, acteur, role).await?;
        if n.conseil_consulte_le > jour {
            return Err(refus(
                "la consultation du conseil de classe ne peut pas être dans le futur",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text || 'bts_credit' || $2::text, 0))")
            .bind(etab)
            .bind(eleve)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if let Some(conseil) = n.conseil_classe_id {
            let connu: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_conseil_classe WHERE etablissement_id = $1 AND id = $2)")
                .bind(etab)
                .bind(conseil)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if !connu {
                return Err(introuvable());
            }
        }
        let lignes: Vec<CreditPropose> = credits_lignes(&mut tx, etab, eleve, n.referentiel_id)
            .await?
            .into_iter()
            .filter(|c| c.acquis == Some(true))
            .collect();
        if lignes.is_empty() {
            return Err(refus("aucune unité validée : rien à attester"));
        }
        let total: i16 = lignes.iter().map(|l| l.credits).sum();
        let e = sqlx::query("SELECT nom, prenom, date_naissance FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(eleve)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let r = sqlx::query("SELECT specialite_code, libelle, arrete_reference FROM ent_bts_referentiel WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(n.referentiel_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let etablissement: Option<String> =
            sqlx::query_scalar("SELECT nom FROM ent_etablissement WHERE id = $1")
                .bind(etab)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let signataire: Option<Option<String>> =
            sqlx::query_scalar("SELECT display_name FROM ent_user WHERE id = $1")
                .bind(acteur)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let naissance: Option<NaiveDate> = e.get("date_naissance");
        let par_le_chef: bool = match crate::personnels::agent_du_user_tx(&mut tx, etab, acteur).await? {
            Some(agent) => sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_agent_fonction af JOIN ent_fonction f ON f.id = af.fonction_id
                                 WHERE af.etablissement_id = $1 AND af.agent_id = $2 AND f.code = 'chef_etablissement'
                                   AND af.annule_le IS NULL AND af.du <= $3 AND (af.au IS NULL OR af.au >= $3))",
            )
            .bind(etab)
            .bind(agent)
            .bind(jour)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?,
            None => false,
        };
        let contenu = ContenuAttestation {
            etablissement: etablissement.unwrap_or_default(),
            etudiant: format!(
                "{} {}",
                e.get::<String, _>("prenom"),
                e.get::<String, _>("nom")
            ),
            naissance,
            specialite: format!(
                "{} ({})",
                r.get::<String, _>("libelle"),
                r.get::<String, _>("specialite_code")
            ),
            arrete: r.get("arrete_reference"),
            conseil_le: n.conseil_consulte_le,
            delivree_le: jour,
            signataire: signataire.flatten().unwrap_or_default(),
            par_le_chef,
            lignes: lignes
                .iter()
                .map(|l| {
                    (
                        l.unite_code.clone(),
                        l.libelle.clone(),
                        l.coefficient_centiemes,
                        l.credits,
                    )
                })
                .collect(),
            total,
        };
        let pdf = rendre_attestation(&contenu);
        let precedente: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_bts_attestation a WHERE etablissement_id = $1 AND eleve_id = $2 AND referentiel_id = $3
                AND NOT EXISTS (SELECT 1 FROM ent_bts_attestation n WHERE n.etablissement_id = a.etablissement_id AND n.remplace_id = a.id)
              ORDER BY delivree_le DESC LIMIT 1",
        )
        .bind(etab)
        .bind(eleve)
        .bind(n.referentiel_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        let cle = ent_object::ObjectStore::key_for(etab, "bts-attestations", id, "pdf");
        // Écriture dans le magasin avant la base : un échec ensuite laisse un objet orphelin, jamais une ligne sans pièce.
        let info = self.objet_put(&cle, &pdf).await?;
        crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some("application/pdf")).await?;
        let objet: Uuid = sqlx::query_scalar(
            "SELECT id FROM ent_objet WHERE etablissement_id = $1 AND cle_objet = $2",
        )
        .bind(etab)
        .bind(&cle)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_bts_attestation (id, etablissement_id, eleve_id, referentiel_id, conseil_classe_id, conseil_consulte_le, total_credits, objet_id, empreinte, delivree_par, remplace_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(n.referentiel_id)
        .bind(n.conseil_classe_id)
        .bind(n.conseil_consulte_le)
        .bind(total)
        .bind(objet)
        .bind(&info.sha256)
        .bind(acteur)
        .bind(precedente)
        .execute(&mut *tx)
        .await
        .map_err(erreur_bts)?;
        for l in &lignes {
            sqlx::query(
                "INSERT INTO ent_bts_attestation_ligne (id, etablissement_id, attestation_id, epreuve_id, unite_code, libelle, coefficient, credits, fondement)
                 VALUES ($1,$2,$3,$4,$5,$6,$7::numeric / 100,$8,$9)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(l.epreuve_id)
            .bind(&l.unite_code)
            .bind(&l.libelle)
            .bind(l.coefficient_centiemes)
            .bind(l.credits)
            .bind(l.fondement.as_deref().unwrap_or("unite_validee"))
            .execute(&mut *tx)
            .await
            .map_err(erreur_bts)?;
        }
        let ev = bts_evt(&mut tx, etab, "documents.genere", id, Some(eleve), acteur).await?;
        bts_notifier(&mut tx, etab, eleve, ev, "Attestation de BTS disponible", "Une attestation descriptive de BTS est disponible. Ouvrez « Mon BTS » pour la télécharger.").await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn bts_attestations(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<AttestationVue>, EntDbError> {
        self.bts_lecture_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = attestations_de(&mut tx, etab, eleve).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// PDF d'une attestation : direction et coordination, l'étudiant lui-même, ou les titulaires d'un étudiant mineur. Un tiers
    /// reçoit « introuvable ».
    pub async fn bts_attestation_pdf(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "SELECT a.eleve_id, a.empreinte, o.cle_objet FROM ent_bts_attestation a JOIN ent_objet o ON o.etablissement_id = a.etablissement_id AND o.id = a.objet_id
              WHERE a.etablissement_id = $1 AND a.id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let eleve: Uuid = r.get("eleve_id");
        tx.commit().await.map_err(db)?;
        if self.bts_lecture_exiger(etab, acteur, role).await.is_err() {
            self.bts_eleve_lisible(etab, acteur, role, Some(eleve))
                .await
                .map_err(|_| introuvable())?;
        }
        self.lire_objet_empreinte(
            etab,
            &r.get::<String, _>("cle_objet"),
            Some(&r.get::<String, _>("empreinte")),
        )
        .await
    }

    /// L'élève que la personne peut suivre : le sien (compte élève), ou celui, **mineur**, d'un titulaire.
    pub(crate) async fn bts_eleve_lisible(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Option<Uuid>,
    ) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let propre: Option<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(p) = propre {
            if demande.is_none_or(|e| e == p) {
                tx.commit().await.map_err(db)?;
                return Ok(p);
            }
        }
        // Sinon : titulaire d'un étudiant mineur à qui la rubrique « notes » est ouverte (D-342).
        let e = demande.ok_or_else(introuvable)?;
        let permis = Role::parse(role) == Some(Role::Parent)
            && bts_enfants_lisibles(&mut tx, etab, acteur)
                .await?
                .contains(&e);
        tx.commit().await.map_err(db)?;
        if permis {
            Ok(e)
        } else {
            Err(introuvable())
        }
    }

    pub async fn bts_stages_controle(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe_bts: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<StageControleLigne>, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::PostbacBts)
            .await?
            && !self
                .a_action_etablissement(etab, acteur, role, Action::StagesLire)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = stages_classe(&mut tx, etab, classe_bts, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Pondération 1,25 des heures en STS (lecture seule, aucun envoi vers la paie). Une ligne de service compte une fois.
    pub async fn bts_ponderation(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
        jour: NaiveDate,
    ) -> Result<PonderationVue, EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        let coefficient = crate::postbac_ref::PONDERATION_STS_CENTIEMES;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows: Vec<(Uuid, String, i64)> = sqlx::query_as(
            "SELECT i.agent_id, COALESCE(p.nom || ' ' || p.prenom, i.agent_id::text), SUM((COALESCE(i.heures_hebdo, s.heures_hebdo, 0) * 100)::int8)::int8
               FROM ent_service_intervenant i
               JOIN ent_service_enseignement s ON s.etablissement_id = i.etablissement_id AND s.id = i.service_id AND s.annee_id = $2 AND s.etat <> 'annule'
               LEFT JOIN ent_agent ag ON ag.etablissement_id = i.etablissement_id AND ag.id = i.agent_id
               LEFT JOIN ent_personne p ON p.etablissement_id = ag.etablissement_id AND p.id = ag.personne_id
              WHERE i.etablissement_id = $1 AND i.nature IN ('titulaire', 'co_enseignant', 'suppleant') AND i.annule_le IS NULL
                AND i.du <= $3 AND (i.au IS NULL OR i.au >= $3)
                AND (EXISTS (SELECT 1 FROM ent_bts_classe c WHERE c.etablissement_id = $1 AND c.annee_id = $2 AND c.classe_id = s.classe_id)
                  OR EXISTS (SELECT 1 FROM ent_postbac_sous_public sp JOIN ent_postbac_unite u ON u.etablissement_id = sp.etablissement_id AND u.id = sp.unite_id
                              WHERE sp.etablissement_id = $1 AND sp.groupe_id = s.groupe_id AND u.nature IN ('section_bts', 'ufa')))
              GROUP BY i.agent_id, p.nom, p.prenom ORDER BY 2",
        )
        .bind(etab)
        .bind(annee)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(PonderationVue {
            coefficient_centiemes: coefficient,
            source: crate::postbac_ref::PONDERATION_STS_SOURCE.to_string(),
            lignes: rows
                .into_iter()
                .map(|(agent_id, agent_nom, h)| PonderationLigne {
                    agent_id,
                    agent_nom,
                    heures_centiemes: h,
                    ponderees_centiemes: (h * coefficient + 50) / 100,
                })
                .collect(),
        })
    }

    /// Réglage d'échéance des habilitations (jours), par établissement.
    pub async fn bts_alerte_habilitation_jours(&self, etab: Uuid) -> Result<i64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v: Option<i64> = sqlx::query_scalar(
            "SELECT valeur_entier FROM ent_parametre WHERE etablissement_id = $1 AND cle = $2",
        )
        .bind(etab)
        .bind(CLE_ALERTE_HABILITATION)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v.unwrap_or(ALERTE_HABILITATION_DEFAUT))
    }

    pub async fn bts_alerte_habilitation_regler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jours: i64,
    ) -> Result<(), EntDbError> {
        self.bts_unites_exiger(etab, acteur, role).await?;
        if !(30..=730).contains(&jours) {
            return Err(refus("l'alerte se règle entre 30 et 730 jours"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_parametre (etablissement_id, cle, type_param, valeur_entier, socle_proprietaire, modifie_par) VALUES ($1,$2,'entier',$3,51,$4)
             ON CONFLICT (etablissement_id, cle) DO UPDATE SET valeur_entier = EXCLUDED.valeur_entier, version = ent_parametre.version + 1, modifie_par = EXCLUDED.modifie_par, modifie_le = now()",
        )
        .bind(etab)
        .bind(CLE_ALERTE_HABILITATION)
        .bind(jours)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Tuiles du tableau de bord du BTS, à la date `jour`.
    pub async fn bts_tableau(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<TableauBts, EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        let alerte = self.bts_alerte_habilitation_jours(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "SELECT
              (SELECT count(*) FROM ent_bts_referentiel WHERE etablissement_id = $1 AND etat = 'brouillon') AS brouillons,
              (SELECT count(*) FROM ent_bts_candidat WHERE etablissement_id = $1 AND etat = 'actif') AS candidats,
              (SELECT count(*) FROM ent_bts_candidat k WHERE k.etablissement_id = $1 AND k.etat = 'actif'
                  AND NOT EXISTS (SELECT 1 FROM ent_bts_mode m WHERE m.etablissement_id = $1 AND m.candidat_id = k.id)) AS sans_mode,
              (SELECT count(*) FROM ent_bts_ccf_lien l JOIN ent_exa_ccf_situation s ON s.etablissement_id = l.etablissement_id AND s.id = l.situation_id
                    JOIN ent_exa_epreuve ep ON ep.etablissement_id = s.etablissement_id AND ep.id = s.epreuve_id
                    JOIN ent_exa_session es ON es.etablissement_id = ep.etablissement_id AND es.id = ep.session_id AND es.etat <> 'annulee'
                  WHERE l.etablissement_id = $1 AND s.etat = 'prevue' AND ent_aujourdhui_etab($1, s.prevue_le) BETWEEN $2 AND $2 + 30) AS ccf,
              (SELECT count(*) FROM ent_bts_habilitation WHERE etablissement_id = $1 AND retire_le IS NULL AND au IS NOT NULL
                  AND au >= $2 AND au <= $2 + $3::int4) AS echeances,
              (SELECT count(*) FROM ent_bts_benefice b WHERE b.etablissement_id = $1 AND b.renonce_le IS NULL AND EXISTS (
                   SELECT 1 FROM ent_bts_candidat k JOIN ent_bts_referentiel f ON f.etablissement_id = k.etablissement_id AND f.id = k.referentiel_id
                     JOIN ent_bts_epreuve e ON e.etablissement_id = f.etablissement_id AND e.referentiel_id = f.id AND e.code = b.epreuve_code
                    WHERE k.etablissement_id = $1 AND k.eleve_id = b.eleve_id AND k.etat = 'actif' AND f.specialite_code = b.specialite_code
                      AND k.session <= b.valable_jusqu_session
                      AND NOT EXISTS (SELECT 1 FROM ent_bts_mode m WHERE m.etablissement_id = $1 AND m.candidat_id = k.id AND m.epreuve_id = e.id AND m.mode = 'benefice'))) AS benefices,
              (SELECT count(*) FROM (
                   SELECT d.eleve_id, d.referentiel_id, array_agg(d.epreuve_id ORDER BY d.epreuve_id) AS acquises
                     FROM (SELECT DISTINCT ON (eleve_id, epreuve_id) eleve_id, referentiel_id, epreuve_id, acquis FROM ent_bts_credit
                            WHERE etablissement_id = $1 ORDER BY eleve_id, epreuve_id, version DESC) d
                    WHERE d.acquis GROUP BY d.eleve_id, d.referentiel_id) g
                 WHERE g.acquises IS DISTINCT FROM (SELECT array_agg(l.epreuve_id ORDER BY l.epreuve_id) FROM ent_bts_attestation_ligne l
                        WHERE l.etablissement_id = $1 AND l.attestation_id = (SELECT a.id FROM ent_bts_attestation a
                              WHERE a.etablissement_id = $1 AND a.eleve_id = g.eleve_id AND a.referentiel_id = g.referentiel_id
                              ORDER BY a.delivree_le DESC LIMIT 1))) AS attestations",
        )
        .bind(etab)
        .bind(jour)
        .bind(alerte as i32)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let classes: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT c.id FROM ent_bts_classe c JOIN ent_annee_scolaire a ON a.etablissement_id = c.etablissement_id AND a.id = c.annee_id AND a.courante
              WHERE c.etablissement_id = $1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut sous = 0;
        for (classe,) in classes {
            sous += stages_classe(&mut tx, etab, classe, jour)
                .await?
                .iter()
                .filter(|l| l.sous_minimum)
                .count() as i64;
        }
        tx.commit().await.map_err(db)?;
        Ok(TableauBts {
            referentiels_brouillon: r.get("brouillons"),
            candidats_actifs: r.get("candidats"),
            candidats_sans_mode: r.get("sans_mode"),
            ccf_a_30_jours: r.get("ccf"),
            habilitations_a_echeance: r.get("echeances"),
            benefices_non_decides: r.get("benefices"),
            attestations_a_delivrer: r.get("attestations"),
            stages_sous_minimum: sous,
            alerte_habilitation_jours: alerte,
        })
    }

    /// « Mon BTS » : les dossiers de candidat actifs de l'étudiant (ou de l'enfant mineur d'un titulaire). Aucune note de CCF.
    pub async fn bts_moi(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        eleve: Option<Uuid>,
        jour: NaiveDate,
    ) -> Result<Vec<MonBts>, EntDbError> {
        let eleves = match self.bts_eleve_lisible(etab, user, role, eleve).await {
            Ok(e) => vec![e],
            // Titulaire sans enfant désigné : tous ses enfants mineurs candidats.
            Err(_) if eleve.is_none() && Role::parse(role) == Some(Role::Parent) => {
                self.bts_enfants_candidats(etab, user).await?
            }
            // Compte d'élève sans dossier rattaché (le menu pose la question à chaque page) : rien à montrer, pas une erreur.
            Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
                if eleve.is_none() && Role::parse(role) == Some(Role::Eleve) =>
            {
                Vec::new()
            }
            Err(e) => return Err(e),
        };
        let mut out = Vec::new();
        for e in eleves {
            out.extend(self.bts_dossiers(etab, e, jour).await?);
        }
        Ok(out)
    }

    async fn bts_enfants_candidats(&self, etab: Uuid, user: Uuid) -> Result<Vec<Uuid>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let enfants = bts_enfants_lisibles(&mut tx, etab, user).await?;
        let v: Vec<Uuid> = sqlx::query_scalar("SELECT DISTINCT eleve_id FROM ent_bts_candidat WHERE etablissement_id = $1 AND etat = 'actif' AND eleve_id = ANY($2)")
            .bind(etab)
            .bind(&enfants)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Dossiers d'un élève dont l'accès est déjà vérifié.
    async fn bts_dossiers(
        &self,
        etab: Uuid,
        eleve: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<MonBts>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve_nom: String = sqlx::query_scalar(
            "SELECT prenom || ' ' || nom FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let candidats = sqlx::query(
            "SELECT k.id, k.referentiel_id, f.libelle, k.session, k.voie, k.forme FROM ent_bts_candidat k
               JOIN ent_bts_referentiel f ON f.etablissement_id = k.etablissement_id AND f.id = k.referentiel_id
              WHERE k.etablissement_id = $1 AND k.eleve_id = $2 AND k.etat = 'actif' ORDER BY k.session DESC",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let benefices = sqlx::query(
            "SELECT b.id, b.eleve_id, (SELECT e.nom || ' ' || e.prenom FROM ent_eleve e WHERE e.etablissement_id = b.etablissement_id AND e.id = b.eleve_id) AS eleve_nom,
                    b.specialite_code, b.epreuve_code, (b.note * 100)::int4 AS note_c, b.session_obtention, b.valable_jusqu_session, b.forme_origine, b.renonce_le
               FROM ent_bts_benefice b WHERE b.etablissement_id = $1 AND b.eleve_id = $2 ORDER BY b.session_obtention DESC, b.epreuve_code",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let benefices: Vec<BeneficeVue> = benefices.iter().map(benefice_depuis).collect();
        let attestations = attestations_de(&mut tx, etab, eleve).await?;
        let mut out = Vec::new();
        for k in candidats {
            let (id, referentiel): (Uuid, Uuid) = (k.get("id"), k.get("referentiel_id"));
            let session: i16 = k.get("session");
            let modes: HashMap<Uuid, String> = lire_modes(&mut tx, etab, id)
                .await?
                .into_iter()
                .map(|m| (m.epreuve_id, m.mode))
                .collect();
            let credits = credits_lignes(&mut tx, etab, eleve, referentiel).await?;
            let ccf: Vec<(String, DateTime<Utc>)> = sqlx::query_as(
                "SELECT DISTINCT s.libelle, s.prevue_le FROM ent_bts_ccf_lien l
                   JOIN ent_exa_ccf_situation s ON s.etablissement_id = l.etablissement_id AND s.id = l.situation_id AND s.etat = 'prevue'
                   JOIN ent_exa_candidat x ON x.etablissement_id = s.etablissement_id AND x.epreuve_id = s.epreuve_id AND x.eleve_id = $2 AND x.retire_le IS NULL
                  WHERE l.etablissement_id = $1 AND ent_aujourdhui_etab($1, s.prevue_le) >= $3 ORDER BY s.prevue_le",
            )
            .bind(etab)
            .bind(eleve)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let stages: Vec<(String, NaiveDate, NaiveDate)> = sqlx::query_as(
                "SELECT DISTINCT p.libelle, p.du, p.au FROM ent_stage_periode p
                   JOIN ent_stage_periode_public x ON x.etablissement_id = p.etablissement_id AND x.periode_id = p.id
                  WHERE p.etablissement_id = $1 AND p.dispositif_code = 'stage_sts' AND p.etat <> 'prevue' AND p.au >= $3
                    AND (x.eleve_id = $2
                      OR x.classe_id IN (SELECT a.classe_id FROM ent_affectation a WHERE a.etablissement_id = $1 AND a.eleve_id = $2 AND a.date_debut <= p.au AND (a.date_fin IS NULL OR a.date_fin >= p.du))
                      OR x.groupe_id IN (SELECT g.groupe_id FROM ent_affectation g WHERE g.etablissement_id = $1 AND g.eleve_id = $2 AND g.groupe_id IS NOT NULL
                                          AND g.date_debut <= p.au AND (g.date_fin IS NULL OR g.date_fin >= p.du)))
                  ORDER BY p.du",
            )
            .bind(etab)
            .bind(eleve)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            out.push(MonBts {
                candidat_id: id,
                eleve_id: eleve,
                eleve_nom: eleve_nom.clone(),
                specialite: k.get("libelle"),
                session,
                voie: k.get("voie"),
                forme: k.get("forme"),
                modes: credits
                    .iter()
                    .map(|c| MonModeBts {
                        epreuve_code: c.epreuve_code.clone(),
                        libelle: c.libelle.clone(),
                        coefficient_centiemes: c.coefficient_centiemes,
                        mode: modes.get(&c.epreuve_id).cloned(),
                    })
                    .collect(),
                ccf_a_venir: ccf
                    .into_iter()
                    .map(|(libelle, prevue_le)| MonCcfBts { libelle, prevue_le })
                    .collect(),
                benefices: benefices.clone(),
                total_credits: credits
                    .iter()
                    .filter(|c| c.acquis == Some(true))
                    .map(|c| i64::from(c.credits))
                    .sum(),
                credits: credits
                    .iter()
                    .filter_map(|c| {
                        c.acquis.map(|acquis| MonCreditBts {
                            unite_code: c.unite_code.clone(),
                            libelle: c.libelle.clone(),
                            credits: if acquis { c.credits } else { 0 },
                            acquis,
                        })
                    })
                    .collect(),
                attestations: attestations
                    .iter()
                    .filter(|a| a.referentiel_id == referentiel)
                    .cloned()
                    .collect(),
                stages: stages
                    .into_iter()
                    .map(|(libelle, du, au)| MonStageBts { libelle, du, au })
                    .collect(),
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Dépôt d'une pièce (arrêté, dérogation, relevé, preuve) : normalisée en PDF désarmé, stockée et empreintée.
    pub async fn bts_piece_deposer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        d: &DepotPiece,
    ) -> Result<Uuid, EntDbError> {
        if self.bts_lecture_exiger(etab, acteur, role).await.is_err() {
            self.bts_unites_exiger(etab, acteur, role).await?;
        }
        use base64::Engine;
        if d.contenu_base64.len() > PIECE_MAX_OCTETS * 4 / 3 + 4 {
            return Err(refus("la pièce dépasse 5 Mo"));
        }
        let octets = base64::engine::general_purpose::STANDARD
            .decode(d.contenu_base64.trim())
            .map_err(|_| refus("pièce illisible"))?;
        if octets.is_empty() || octets.len() > PIECE_MAX_OCTETS {
            return Err(refus("la pièce est vide ou dépasse 5 Mo"));
        }
        let pdf = match d.mime_type.as_str() {
            "application/pdf" => desarmer_pdf(&octets).map(|x| x.octets),
            "image/jpeg" | "image/png" => images_en_pdf(&[octets.as_slice()]).map(|x| x.pdf),
            _ => return Err(refus("seuls les PDF, JPEG et PNG sont acceptés")),
        }
        .map_err(|_| refus("pièce refusée : fichier abîmé ou protégé"))?;
        let cle = ent_object::ObjectStore::key_for(etab, "bts-pieces", Uuid::new_v4(), "pdf");
        self.stocker_objet(etab, &cle, Some("application/pdf"), &pdf)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id: Uuid = sqlx::query_scalar(
            "SELECT id FROM ent_objet WHERE etablissement_id = $1 AND cle_objet = $2",
        )
        .bind(etab)
        .bind(&cle)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }
}

struct ContenuAttestation {
    etablissement: String,
    etudiant: String,
    naissance: Option<NaiveDate>,
    specialite: String,
    arrete: String,
    conseil_le: NaiveDate,
    delivree_le: NaiveDate,
    signataire: String,
    /// Faux : un délégué signe « pour le chef d'établissement ».
    par_le_chef: bool,
    /// (unité, libellé, coefficient en centièmes, crédits).
    lignes: Vec<(String, String, i32, i16)>,
    total: i16,
}

/// PDF de l'attestation : ne lit rien d'autre que son contenu (mêmes entrées, mêmes octets).
fn rendre_attestation(c: &ContenuAttestation) -> Vec<u8> {
    use chrono::Datelike;
    use ent_pdf::{Align, Colonne, Document, Ligne, Meta, Tableau};
    let fr = |d: NaiveDate| format!("{:02}/{:02}/{}", d.day(), d.month(), d.year());
    let meta = Meta {
        titre: "Attestation descriptive de BTS".into(),
        auteur: "ScolIA".into(),
        creation: Some(ent_pdf::DateHeure {
            an: c.delivree_le.year() as u16,
            mois: c.delivree_le.month() as u8,
            jour: c.delivree_le.day() as u8,
            heure: 12,
            minute: 0,
            seconde: 0,
        }),
    };
    let mut d = Document::new(meta).avec_pied("Article D643-34 du code de l'éducation");
    d.titre("Attestation descriptive du parcours de brevet de technicien supérieur");
    d.paragraphe(&c.etablissement);
    d.paragraphe(&format!(
        "Étudiant : {}{}",
        c.etudiant,
        c.naissance
            .map(|n| format!(", né(e) le {}", fr(n)))
            .unwrap_or_default()
    ));
    d.paragraphe(&format!("Spécialité : {} — {}", c.specialite, c.arrete));
    d.paragraphe("Unités validées et crédits européens correspondants, en proportion des coefficients des épreuves.");
    let mut t = Tableau::new(vec![
        Colonne::new("Unité", 0.6, Align::Gauche),
        Colonne::new("Épreuve", 3.4, Align::Gauche),
        Colonne::new("Coefficient", 1.0, Align::Centre),
        Colonne::new("Crédits", 0.8, Align::Centre),
    ]);
    for (unite, libelle, coef, credits) in &c.lignes {
        t.lignes.push(Ligne::new(vec![
            unite.clone(),
            libelle.clone(),
            format!("{},{:02}", coef / 100, coef % 100),
            credits.to_string(),
        ]));
    }
    t.lignes.push(Ligne::grasse(vec![
        String::new(),
        "Total".into(),
        String::new(),
        c.total.to_string(),
    ]));
    d.tableau(&t);
    d.paragraphe(&format!(
        "Conseil de classe consulté le {}.",
        fr(c.conseil_le)
    ));
    let qualite = if c.par_le_chef {
        "Le chef d'établissement :"
    } else {
        "Pour le chef d'établissement,"
    };
    d.paragraphe(&format!(
        "Fait le {}. {qualite} {}",
        fr(c.delivree_le),
        c.signataire
    ));
    d.octets()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(a: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, d).unwrap()
    }

    #[test]
    fn jours_ouvres_sans_week_end() {
        assert_eq!(jours_ouvres(j(2027, 1, 4), j(2027, 1, 15)), 10);
        assert_eq!(jours_ouvres(j(2027, 1, 9), j(2027, 1, 10)), 0);
    }

    #[test]
    fn jours_de_stage_par_annee() {
        let j = |a, m, d| NaiveDate::from_ymd_opt(a, m, d).unwrap();
        // Deux stages de six semaines sur deux années : 60 jours au total, 30 par année (sous le seuil de gratification).
        let p = [
            (j(2027, 1, 4), j(2027, 2, 12)),
            (j(2028, 1, 3), j(2028, 2, 11)),
        ];
        assert_eq!(jours_couverts(p.into_iter()), 60);
        assert_eq!(jours_couverts(p.into_iter().skip(1)), 30);
    }

    #[test]
    fn attestation_deterministe_et_lisible() {
        let c = ContenuAttestation {
            etablissement: "Lycée".into(),
            etudiant: "Ana Test".into(),
            naissance: Some(j(2006, 3, 2)),
            specialite: "Comptabilité (CG)".into(),
            arrete: "arrêté".into(),
            conseil_le: j(2027, 6, 1),
            delivree_le: j(2027, 6, 30),
            signataire: "Direction".into(),
            par_le_chef: false,
            lignes: vec![("U1".into(), "Culture".into(), 400, 14)],
            total: 14,
        };
        let pdf = rendre_attestation(&c);
        assert_eq!(pdf, rendre_attestation(&c));
        assert!(ent_pdf::releve::texte(&pdf).contains("Ana Test"));
    }
}
