//! Socle 4, lot A4a (`04_ADMINISTRATIF.md` §8.6 ; ADM-32, ADM-35) : qualité juridique d'un lien et décisions sur l'autorité.
//!
//! * La qualité (titulaire conjoint ou exclusif, autorité retirée, tuteur, délégataire, service gardien, tiers digne de confiance…)
//!   est posée par une **décision** enregistrée en ajout seul (`ent_eleve_lien_decision`) : date d'effet, référence de la pièce, motif
//!   scellé (lisible avec F4 seulement). Une erreur de saisie se corrige par une décision de nature `correction`, jamais par un effacement.
//! * `autorite_parentale` reste la projection lue partout (contrôles famille, signatures) : la décision la met à jour dans la même
//!   transaction ; retirer l'autorité retire aussi le droit d'autoriser les sorties.
//! * Un **aperçu** calcule les effets sans rien écrire. Si aucun titulaire ne reste, l'effet `aucun_titulaire_restant` est signalé :
//!   la décision reste possible (cas réel d'un tuteur à désigner) mais l'agent est prévenu.
//! * Droits : écriture `liens.juridique.gerer` (agent en conflit d'intérêts refusé, R-A18) ; lecture `responsables.juridique.lire`,
//!   motif avec `responsables.protege.lire` (F4). Ni motif, ni pièce, ni nom dans le journal ni dans les événements.
//! * Hors de ce lot : procuration ADM-83, correspondant, relais, majorité (A4b).

use super::*;
use crate::champs_chiffres::ChampsSensibles;
use crate::service::RefusMetier;
use crate::tenant_tx::TenantTx;
use ent_types::dossier_liens_juridiques::*;

const TABLE_DECISION: &str = "ent_eleve_lien_decision";

pub const QUALITES_LIEN: [&str; 10] = [
    "titulaire_conjoint",
    "titulaire_exclusif",
    "sans_autorite",
    "autorite_retiree",
    "tuteur",
    "delegataire",
    "service_gardien",
    "tiers_digne_confiance",
    "representant_majeur",
    "aucune",
];
/// Qualités qui portent l'autorité parentale (ou son exercice).
const QUALITES_AUTORITE: [&str; 4] = [
    "titulaire_conjoint",
    "titulaire_exclusif",
    "tuteur",
    "delegataire",
];
/// Qualités qui exigent la référence d'une pièce (jugement, ordonnance, délégation…).
const QUALITES_AVEC_PIECE: [&str; 6] = [
    "titulaire_exclusif",
    "autorite_retiree",
    "tuteur",
    "delegataire",
    "service_gardien",
    "tiers_digne_confiance",
];

fn coffre_decision() -> ChampsSensibles {
    ChampsSensibles::depuis_env()
}

struct LienLu {
    eleve_id: Uuid,
    personne_id: Uuid,
    autorite: bool,
    sorties: bool,
    qualite: String,
    majeur: bool,
    date_debut: Option<NaiveDate>,
    date_fin: Option<NaiveDate>,
}

async fn lien_lire_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    lien_id: Uuid,
    verrou: bool,
) -> Result<LienLu, EntDbError> {
    let sql = format!(
        "SELECT eleve_id, personne_id, autorite_parentale, peut_autoriser_sorties,
                COALESCE(qualite, CASE WHEN autorite_parentale THEN 'titulaire_conjoint' ELSE 'sans_autorite' END),
                date_debut, date_fin, lien = 'eleve_majeur'
           FROM ent_eleve_lien WHERE etablissement_id = $1 AND id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    );
    let r: Option<(
        Uuid,
        Uuid,
        bool,
        bool,
        String,
        Option<NaiveDate>,
        Option<NaiveDate>,
        bool,
    )> = sqlx::query_as(&sql)
        .bind(etab)
        .bind(lien_id)
        .fetch_optional(conn)
        .await
        .map_err(db)?;
    let Some((eleve_id, personne_id, autorite, sorties, qualite, date_debut, date_fin, majeur)) = r
    else {
        return Err(EntDbError::Domain(DomainError::NotFound));
    };
    Ok(LienLu {
        eleve_id,
        personne_id,
        autorite,
        sorties,
        qualite,
        majeur,
        date_debut,
        date_fin,
    })
}

/// Autres liens de l'élève qui portent l'autorité aujourd'hui (non suspendus, non terminés).
async fn autres_titulaires_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve_id: Uuid,
    lien_id: Uuid,
) -> Result<i64, EntDbError> {
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_eleve_lien_actif a
          WHERE a.etablissement_id = $1 AND a.eleve_id = $2 AND a.id <> $3 AND a.autorite_parentale",
    )
    .bind(etab)
    .bind(eleve_id)
    .bind(lien_id)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(n)
}

impl PgEnt {
    /// ADM-32 : poser la qualité juridique d'un lien (décision ou correction), avec aperçu des effets.
    #[allow(clippy::too_many_arguments)]
    pub async fn lien_decision_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lien_id: Uuid,
        body: &DecisionAutoriteBody,
    ) -> Result<DecisionAutoriteDto, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::LiensJuridiqueGerer)
            .await?;
        let qualite = body.qualite.trim();
        if !QUALITES_LIEN.contains(&qualite) {
            return Err(invalide("qualité juridique inconnue"));
        }
        let motif = body.motif.trim();
        if motif.chars().count() < 3 || motif.chars().count() > 500 {
            return Err(invalide("motif obligatoire (3 à 500 caractères)"));
        }
        let piece = body
            .reference_piece
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty());
        if piece.is_some_and(|p| p.chars().count() > 120) {
            return Err(invalide("référence de pièce trop longue (120 caractères)"));
        }
        if QUALITES_AVEC_PIECE.contains(&qualite) && piece.is_none() {
            return Err(invalide(
                "la référence de la pièce (jugement, ordonnance, délégation) est obligatoire pour cette qualité",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let avant = lien_lire_tx(&mut tx, etab, lien_id, !body.apercu).await?;
        self.exiger_pas_de_conflit(etab, actor, role, avant.eleve_id)
            .await?;
        if avant.majeur && !matches!(qualite, "aucune" | "sans_autorite" | "representant_majeur") {
            return Err(invalide(
                "le lien de l'élève majeur avec lui-même ne porte aucune autorité parentale",
            ));
        }
        let aujourdhui = aujourdhui_tx(&mut tx, etab).await?;
        if avant.date_fin.is_some_and(|f| f < aujourdhui) {
            return Err(conflit("lien terminé : aucune décision possible"));
        }
        let effet_du = body.effet_du.unwrap_or(aujourdhui);
        if effet_du > aujourdhui {
            return Err(invalide("la date d'effet ne peut pas être dans le futur"));
        }
        if avant.date_debut.is_some_and(|d| effet_du < d) {
            return Err(invalide("la date d'effet précède le début du lien"));
        }
        if avant.qualite == qualite {
            return Err(conflit("cette qualité est déjà celle du lien"));
        }
        let autorite_apres = QUALITES_AUTORITE.contains(&qualite);
        let mut effets: Vec<String> = Vec::new();
        if avant.autorite && !autorite_apres {
            effets.push("autorite_retiree".into());
            if avant.sorties {
                effets.push("sorties_retirees".into());
            }
        }
        if !avant.autorite && autorite_apres {
            effets.push("autorite_accordee".into());
        }
        let autres = autres_titulaires_tx(&mut tx, etab, avant.eleve_id, lien_id).await?;
        if !autorite_apres && autres == 0 {
            effets.push("aucun_titulaire_restant".into());
        }
        if qualite == "titulaire_exclusif" && autres > 0 {
            effets.push("autre_titulaire_a_examiner".into());
        }
        let dto = DecisionAutoriteDto {
            lien_id,
            enregistree: !body.apercu,
            qualite_avant: avant.qualite.clone(),
            qualite_apres: qualite.to_string(),
            autorite_avant: avant.autorite,
            autorite_apres,
            effets,
        };
        if body.apercu {
            return Ok(dto);
        }
        let id = Uuid::new_v4();
        let scelle = coffre_decision()
            .sceller(TABLE_DECISION, "motif_scelle", id, motif)
            .map_err(EntDbError::Domain)?;
        if body.correction {
            let (n,): (i64,) = sqlx::query_as(
                "SELECT count(*) FROM ent_eleve_lien_decision WHERE etablissement_id = $1 AND lien_id = $2 AND nature <> 'fin'",
            )
            .bind(etab)
            .bind(lien_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if n == 0 {
                return Err(conflit("aucune décision à corriger"));
            }
        }
        let nature = if body.correction {
            "correction"
        } else {
            "decision"
        };
        sqlx::query(
            "INSERT INTO ent_eleve_lien_decision
                (id, etablissement_id, lien_id, eleve_id, personne_id, nature, qualite_avant, qualite_apres,
                 autorite_avant, autorite_apres, effet_du, reference_piece, motif_scelle, enregistre_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)",
        )
        .bind(id)
        .bind(etab)
        .bind(lien_id)
        .bind(avant.eleve_id)
        .bind(avant.personne_id)
        .bind(nature)
        .bind(&avant.qualite)
        .bind(qualite)
        .bind(avant.autorite)
        .bind(autorite_apres)
        .bind(effet_du)
        .bind(piece)
        .bind(&scelle)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_eleve_lien SET qualite = $3, autorite_parentale = $4,
                    peut_autoriser_sorties = peut_autoriser_sorties AND $4, updated_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(lien_id)
        .bind(qualite)
        .bind(autorite_apres)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let payload = json!({
            "lien_id": lien_id, "decision_id": id, "nature": nature,
            "qualite_avant": avant.qualite, "qualite_apres": qualite,
            "autorite_parentale": autorite_apres, "effets": dto.effets,
        });
        journal_tx(
            &mut tx,
            etab,
            Some(avant.eleve_id),
            "lien_qualite_changee",
            "Qualité juridique d'un lien modifiée",
            payload.clone(),
            false,
            actor,
        )
        .await?;
        publier_tx(
            &mut tx,
            etab,
            types::LIEN_QUALITE_CHANGEE,
            AggregateKind::Eleve,
            avant.eleve_id,
            Some(avant.eleve_id),
            payload,
            actor,
        )
        .await?;
        commit(tx).await?;
        Ok(dto)
    }

    /// Mettre fin à un lien (dernier jour). Le lien reste dans l'historique ; l'autorité cesse avec lui.
    pub async fn lien_clore_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lien_id: Uuid,
        body: &CloreLienBody,
    ) -> Result<DecisionAutoriteDto, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        // Retirer l'autorité d'un titulaire est une décision juridique : droit dédié.
        let porte: Option<(bool,)> = sqlx::query_as(
            "SELECT autorite_parentale FROM ent_eleve_lien WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(lien_id)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        if porte.is_some_and(|p| p.0) {
            self.dossier_exiger_action(etab, actor, role, Action::LiensJuridiqueGerer)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let avant = lien_lire_tx(&mut tx, etab, lien_id, true).await?;
        self.exiger_pas_de_conflit(etab, actor, role, avant.eleve_id)
            .await?;
        if avant.majeur {
            return Err(conflit(
                "le lien de l'élève majeur avec lui-même ne se clôt pas",
            ));
        }
        let aujourdhui = aujourdhui_tx(&mut tx, etab).await?;
        let fin = body.date_fin.unwrap_or(aujourdhui);
        if fin > aujourdhui {
            return Err(invalide("la date de fin ne peut pas être dans le futur"));
        }
        if avant.date_fin.is_some_and(|f| fin > f) {
            return Err(conflit("un lien ne peut pas être prolongé par une fin"));
        }
        if avant.date_debut.is_some_and(|d| fin < d) {
            return Err(invalide("la date de fin précède le début du lien"));
        }
        if avant.date_fin.is_some_and(|f| f < aujourdhui) {
            return Err(conflit("lien déjà terminé"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_eleve_lien_decision
                (id, etablissement_id, lien_id, eleve_id, personne_id, nature, qualite_avant, qualite_apres,
                 autorite_avant, autorite_apres, effet_du, enregistre_par)
             VALUES ($1,$2,$3,$4,$5,'fin',$6,$6,$7,$8,$9,$10)",
        )
        .bind(id)
        .bind(etab)
        .bind(lien_id)
        .bind(avant.eleve_id)
        .bind(avant.personne_id)
        .bind(&avant.qualite)
        .bind(avant.autorite)
        .bind(avant.autorite && fin >= aujourdhui)
        .bind(fin)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_eleve_lien SET date_fin = $3, updated_at = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(lien_id)
        .bind(fin)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let mut effets = Vec::new();
        if avant.autorite && fin < aujourdhui {
            effets.push("autorite_retiree".to_string());
            if autres_titulaires_tx(&mut tx, etab, avant.eleve_id, lien_id).await? == 0 {
                effets.push("aucun_titulaire_restant".to_string());
            }
        }
        let payload =
            json!({ "lien_id": lien_id, "decision_id": id, "date_fin": fin, "effets": effets });
        journal_tx(
            &mut tx,
            etab,
            Some(avant.eleve_id),
            "lien_clos",
            "Lien d'un responsable terminé",
            payload.clone(),
            false,
            actor,
        )
        .await?;
        publier_tx(
            &mut tx,
            etab,
            types::LIEN_CLOS,
            AggregateKind::Eleve,
            avant.eleve_id,
            Some(avant.eleve_id),
            payload,
            actor,
        )
        .await?;
        commit(tx).await?;
        Ok(DecisionAutoriteDto {
            lien_id,
            enregistree: true,
            qualite_avant: avant.qualite.clone(),
            qualite_apres: avant.qualite,
            autorite_avant: avant.autorite,
            autorite_apres: avant.autorite && fin >= aujourdhui,
            effets,
        })
    }

    /// Historique des décisions d'un lien. Le motif n'est ouvert qu'avec F4.
    pub async fn lien_decisions_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lien_id: Uuid,
    ) -> Result<HistoriqueLienDto, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::ResponsablesJuridiqueLire)
            .await?;
        let mut avec_motif = self
            .a_action_etablissement(etab, actor, role, Action::ResponsablesProtegeLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lien = lien_lire_tx(&mut tx, etab, lien_id, false).await?;
        // Agent en conflit d'intérêts : l'historique reste lisible, jamais les motifs (R-A18).
        if avec_motif
            && self
                .conflit_interet_eleve(etab, actor, role, lien.eleve_id)
                .await?
                .is_some()
        {
            avec_motif = false;
        }
        let lignes: Vec<(
            Uuid,
            String,
            String,
            String,
            NaiveDate,
            Option<String>,
            Option<String>,
            DateTime<Utc>,
        )> = sqlx::query_as(
            "SELECT id, nature, qualite_avant, qualite_apres, effet_du, reference_piece, motif_scelle, enregistre_le
               FROM ent_eleve_lien_decision WHERE etablissement_id = $1 AND lien_id = $2
              ORDER BY enregistre_le, id",
        )
        .bind(etab)
        .bind(lien_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut decisions = Vec::with_capacity(lignes.len());
        for (id, nature, qa, qp, effet_du, reference_piece, scelle, enregistre_le) in lignes {
            let motif = match (avec_motif, scelle) {
                (true, Some(s)) => Some(
                    coffre_decision()
                        .ouvrir(TABLE_DECISION, "motif_scelle", id, &s)
                        .map_err(EntDbError::Domain)?,
                ),
                _ => None,
            };
            decisions.push(DecisionLienDto {
                id,
                nature,
                qualite_avant: qa,
                qualite_apres: qp,
                effet_du,
                reference_piece,
                motif,
                enregistre_le,
            });
        }
        Ok(HistoriqueLienDto {
            lien_id,
            qualite_courante: lien.qualite,
            decisions,
            motifs_masques: !avec_motif,
        })
    }
}

fn conflit(msg: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Conflit, msg)
}
