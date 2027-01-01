//! Socle 23, lot B4 « procès-verbal et synthèse des délégués » (`docs/socles/23_BULLETINS.md` §7.6, BUL-148 à BUL-152).
//!
//! * **BUL-148** le secrétaire de séance (ou le président) prend les notes : synthèse de la classe et interventions des
//!   délégués, en brouillon, pendant ou après la séance ;
//! * **BUL-150** l'aperçu du procès-verbal : date, présidence effective, présents, excusés, absents, **liste des décisions**
//!   (mentions, propositions, avis) **sans** les appréciations ni les échanges sur les cas individuels (§7.6) ;
//! * **BUL-151** le président valide : le procès-verbal est figé (déclencheur) ; le conseil doit être `tenu` ;
//! * **BUL-152** la synthèse pour les délégués des parents : validée par le président, **aucune donnée individuelle**
//!   (le service refuse un texte qui cite le nom ou le prénom d'un élève de la classe) ;
//! * les événements ne portent que des identifiants (R-V17).
//!
//! Hors de ce lot : versement du procès-verbal au socle 7 (document émis immuable, `document_id` reste vide), génération
//! du texte par l'IA (BUL-150, N2), avis sur les vœux et les spécialités (socle de l'orientation), décision d'orientation.

use crate::conseils_b1::date_arret;
use crate::finances::publier;
use crate::internat_nuit::{conflit, db, refus};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_events::{types, AggregateKind};
use ent_types::conseils::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

/// Caractères de mise en forme ou d'espacement invisibles (U+00AD, U+200B…, U+2060…, espaces exotiques) : refusés, ils
/// serviraient à couper un nom pour échapper au contrôle.
fn est_invisible(c: char) -> bool {
    matches!(c, '\u{00AD}' | '\u{034F}' | '\u{061C}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206F}' | '\u{FEFF}')
        || (c.is_whitespace() && c != ' ' && c != '\n')
}

/// Ramène un mot à des lettres sans accent, en minuscules, pour comparer des noms.
fn plier(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .flat_map(|c| match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => vec!['a'],
            'è' | 'é' | 'ê' | 'ë' => vec!['e'],
            'ì' | 'í' | 'î' | 'ï' => vec!['i'],
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => vec!['o'],
            'ù' | 'ú' | 'û' | 'ü' => vec!['u'],
            'ç' => vec!['c'],
            'ñ' => vec!['n'],
            'ÿ' | 'ý' => vec!['y'],
            'œ' => vec!['o', 'e'],
            'æ' => vec!['a', 'e'],
            autre => vec![autre],
        })
        .collect()
}

fn texte_pv(v: &Option<String>, max: usize) -> Result<Option<String>, EntDbError> {
    match v {
        None => Ok(None),
        Some(t) => {
            let normalise = t.replace("\r\n", "\n");
            let t = normalise.trim();
            if t.is_empty()
                || t.chars().count() > max
                || t.chars()
                    .any(|c| (c.is_control() && c != '\n') || est_invisible(c))
            {
                return Err(refus(
                    "texte : au plus 4000 caractères (2000 pour la synthèse des délégués), sans caractère de contrôle",
                ));
            }
            Ok(Some(t.to_string()))
        }
    }
}

type LignePv = (
    String,
    Option<String>,
    Option<String>,
    Option<Uuid>,
    Option<DateTime<Utc>>,
    i32,
);

fn pv_dto(conseil: Uuid, l: LignePv) -> PvDto {
    PvDto {
        conseil_id: conseil,
        etat: l.0,
        texte_synthese: l.1,
        interventions_delegues: l.2,
        valide_par: l.3,
        valide_le: l.4,
        version: l.5,
    }
}

async fn pv_de(
    conn: &mut PgConnection,
    etab: Uuid,
    conseil: Uuid,
) -> Result<Option<PvDto>, EntDbError> {
    let l: Option<LignePv> = sqlx::query_as(
        "SELECT etat, texte_synthese, interventions_delegues, valide_par, valide_le, version FROM cns_pv \
          WHERE etablissement_id = $1 AND conseil_id = $2",
    )
    .bind(etab)
    .bind(conseil)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(l.map(|l| pv_dto(conseil, l)))
}

/// Un refus du déclencheur (23514 : figé, hors séance) est un conflit, pas une panne.
fn ecr(e: sqlx::Error) -> EntDbError {
    match &e {
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23514") => {
            conflit("écriture refusée : le document est figé ou la séance n'est pas en cours")
        }
        _ => db(e),
    }
}

fn ecriture_possible(etat: &str) -> Result<(), EntDbError> {
    if matches!(etat, "en_seance" | "tenu" | "reouvert") {
        Ok(())
    } else {
        Err(conflit(
            "le procès-verbal s'écrit pendant ou après la séance",
        ))
    }
}

impl PgEnt {
    // ───────────────────────── Procès-verbal (BUL-148, BUL-150, BUL-151) ─────────────────────────

    /// Prend (ou remplace) les notes du procès-verbal tant qu'il est en brouillon. Secrétaire de séance ou président.
    pub async fn noter_pv_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        b: &PvSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<PvDto, EntDbError> {
        let synthese = texte_pv(&b.texte_synthese, 4000)?;
        let interventions = texte_pv(&b.interventions_delegues, 4000)?;
        if synthese.is_none() && interventions.is_none() {
            return Err(refus("au moins un des deux textes est obligatoire"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = self
            .exiger_seance(&mut tx, etab, actor, role, conseil, false, maintenant)
            .await?;
        ecriture_possible(&s.ctx.etat)?;
        if let Some(pv) = pv_de(&mut tx, etab, conseil).await? {
            if pv.etat == "valide" {
                return Err(conflit("le procès-verbal est validé : il est figé"));
            }
        }
        let l: LignePv = sqlx::query_as(
            "INSERT INTO cns_pv (id, etablissement_id, conseil_id, texte_synthese, interventions_delegues, modifie_par, cree_le, modifie_le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$7) \
             ON CONFLICT (etablissement_id, conseil_id) DO UPDATE SET \
                    texte_synthese = COALESCE(EXCLUDED.texte_synthese, cns_pv.texte_synthese), \
                    interventions_delegues = COALESCE(EXCLUDED.interventions_delegues, cns_pv.interventions_delegues), \
                    version = cns_pv.version + 1, \
                    modifie_par = EXCLUDED.modifie_par, modifie_le = EXCLUDED.modifie_le \
             RETURNING etat, texte_synthese, interventions_delegues, valide_par, valide_le, version",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(conseil)
        .bind(&synthese)
        .bind(&interventions)
        .bind(actor)
        .bind(maintenant)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecr)?;
        tx.commit().await.map_err(db)?;
        Ok(pv_dto(conseil, l))
    }

    /// Aperçu du procès-verbal : tout ce qui est calculé, plus les notes. Secrétaire de séance ou président.
    pub async fn apercu_pv_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<PvApercuDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = self
            .exiger_seance(&mut tx, etab, actor, role, conseil, false, maintenant)
            .await?;
        let (designe, serie): (Uuid, Option<Uuid>) = sqlx::query_as(
            "SELECT president_user_id, serie_id FROM cns_conseil WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(conseil)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let president =
            crate::conseils_b2::president_a(&mut tx, etab, conseil, designe, serie, maintenant)
                .await?;
        let presences: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT user_id, presence FROM cns_participant WHERE etablissement_id = $1 AND conseil_id = $2 \
              ORDER BY user_id",
        )
        .bind(etab)
        .bind(conseil)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let par = |codes: &[&str]| -> Vec<Uuid> {
            presences
                .iter()
                .filter(|(_, p)| codes.contains(&p.as_str()))
                .map(|(u, _)| *u)
                .collect()
        };
        let examens: Vec<(Uuid, Uuid, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT id, eleve_id, proposition_nature, avis_examen FROM cns_examen \
              WHERE etablissement_id = $1 AND conseil_id = $2 AND etat = 'arrete' ORDER BY eleve_id",
        )
        .bind(etab)
        .bind(conseil)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut decisions = Vec::new();
        for (id, eleve_id, nature, avis) in examens {
            let mentions: Vec<Uuid> = sqlx::query_scalar(
                "SELECT mention_type_id FROM cns_examen_mention WHERE etablissement_id = $1 AND examen_id = $2 \
                  ORDER BY mention_type_id",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            decisions.push(DecisionPvDto {
                eleve_id,
                mention_type_ids: mentions,
                proposition_nature: nature,
                avis_examen: avis,
            });
        }
        let pv = pv_de(&mut tx, etab, conseil).await?;
        Ok(PvApercuDto {
            conseil_id: conseil,
            debut: s.ctx.debut,
            president_user_id: president,
            presents: par(&["present", "distance"]),
            excuses: par(&["excuse"]),
            absents: par(&["absent"]),
            decisions,
            pv,
        })
    }

    /// Valide le procès-verbal : le conseil est `tenu`, le brouillon a sa synthèse ; il est figé ensuite. Président seul.
    pub async fn valider_pv_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        version_vue: i32,
        maintenant: DateTime<Utc>,
    ) -> Result<PvDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = self
            .exiger_seance(&mut tx, etab, actor, role, conseil, true, maintenant)
            .await?;
        sqlx::query(
            "SELECT 1 FROM cns_pv WHERE etablissement_id = $1 AND conseil_id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(conseil)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if s.ctx.etat != "tenu" {
            return Err(conflit(
                "le procès-verbal se valide une fois le conseil tenu",
            ));
        }
        let pv = pv_de(&mut tx, etab, conseil)
            .await?
            .ok_or_else(|| conflit("aucune note de procès-verbal à valider"))?;
        if pv.etat == "valide" {
            return Err(conflit("le procès-verbal est déjà validé"));
        }
        if pv.texte_synthese.is_none() {
            return Err(conflit("la synthèse de la classe manque au procès-verbal"));
        }
        if pv.version != version_vue {
            return Err(conflit(
                "le procès-verbal a changé depuis votre relecture : relisez-le avant de le valider",
            ));
        }
        let l: LignePv = sqlx::query_as(
            "UPDATE cns_pv SET etat = 'valide', valide_par = $3, valide_le = $4, version = version + 1, \
                    modifie_par = $3, modifie_le = $4 WHERE etablissement_id = $1 AND conseil_id = $2 \
                AND valide_le IS NULL AND texte_synthese IS NOT NULL \
             RETURNING etat, texte_synthese, interventions_delegues, valide_par, valide_le, version",
        )
        .bind(etab)
        .bind(conseil)
        .bind(actor)
        .bind(maintenant)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecr)?;
        publier(
            &mut tx,
            etab,
            types::CONSEILS_PV_PRODUIT,
            AggregateKind::Conseil,
            conseil,
            None,
            json!({ "conseil_id": conseil }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(pv_dto(conseil, l))
    }

    /// Clôt le conseil tenu : procès-verbal et synthèse des délégués validés. Plus rien ne se rouvre ensuite.
    pub async fn clore_conseil_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = self
            .exiger_seance(&mut tx, etab, actor, role, conseil, true, maintenant)
            .await?;
        if s.ctx.etat != "tenu" {
            return Err(conflit("seul un conseil tenu se clôt"));
        }
        let pv = pv_de(&mut tx, etab, conseil).await?;
        if !pv.is_some_and(|p| p.etat == "valide") {
            return Err(conflit("validez d'abord le procès-verbal"));
        }
        let synthese: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM cns_synthese_delegues WHERE etablissement_id = $1 AND conseil_id = $2 AND valide_le IS NOT NULL)",
        )
        .bind(etab)
        .bind(conseil)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !synthese {
            return Err(conflit("validez d'abord la synthèse des délégués"));
        }
        let n = sqlx::query(
            "UPDATE cns_conseil SET etat = 'clos', version = version + 1, modifie_par = $3, modifie_le = $4 \
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'tenu'",
        )
        .bind(etab)
        .bind(conseil)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(ecr)?
        .rows_affected();
        if n != 1 {
            return Err(conflit("le conseil a changé d'état"));
        }
        tx.commit().await.map_err(db)
    }

    // ───────────────────────── Synthèse pour les délégués (BUL-152) ─────────────────────────

    /// Rédige (ou remplace) la synthèse anonyme tant qu'elle n'est pas validée. Aucune donnée individuelle : un texte qui
    /// cite le nom ou le prénom d'un élève de la classe est refusé.
    pub async fn noter_synthese_delegues_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        b: &SyntheseDelegueSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<SyntheseDelegueDto, EntDbError> {
        let texte =
            texte_pv(&Some(b.texte.clone()), 2000)?.ok_or_else(|| refus("texte obligatoire"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = self
            .exiger_seance(&mut tx, etab, actor, role, conseil, false, maintenant)
            .await?;
        ecriture_possible(&s.ctx.etat)?;
        let jour = date_arret(&mut tx, etab, s.ctx.periode_id, s.ctx.classe_id)
            .await?
            .unwrap_or_else(|| s.ctx.debut.date_naive());
        let noms: Vec<(String, String)> = sqlx::query_as(
            "SELECT DISTINCT e.nom, e.prenom FROM ent_affectation a JOIN ent_eleve e \
               ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id \
              WHERE a.etablissement_id = $1 AND a.classe_id = $2 AND a.date_debut <= $3 \
                AND (a.date_fin IS NULL OR a.date_fin >= $3) \
                OR a.etablissement_id = $1 AND a.classe_id = $2 AND a.date_debut <= $4 AND (a.date_fin IS NULL OR a.date_fin >= $4)",
        )
        .bind(etab)
        .bind(s.ctx.classe_id)
        .bind(jour)
        .bind(s.ctx.debut.date_naive())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if cite_un_eleve(&texte, &noms) {
            return Err(refus(
                "la synthèse pour les délégués ne cite aucun élève : aucune donnée individuelle",
            ));
        }
        let existant: Option<Option<DateTime<Utc>>> = sqlx::query_scalar(
            "SELECT valide_le FROM cns_synthese_delegues WHERE etablissement_id = $1 AND conseil_id = $2",
        )
        .bind(etab)
        .bind(conseil)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if matches!(existant, Some(Some(_))) {
            return Err(conflit("la synthèse est validée : elle est figée"));
        }
        sqlx::query(
            "INSERT INTO cns_synthese_delegues (id, etablissement_id, conseil_id, texte, modifie_par, cree_le, modifie_le) \
             VALUES ($1,$2,$3,$4,$5,$6,$6) \
             ON CONFLICT (etablissement_id, conseil_id) DO UPDATE SET texte = EXCLUDED.texte, \
                    modifie_par = EXCLUDED.modifie_par, modifie_le = EXCLUDED.modifie_le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(conseil)
        .bind(&texte)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(SyntheseDelegueDto {
            conseil_id: conseil,
            texte,
            valide_par: None,
            valide_le: None,
            modifie_le: maintenant,
        })
    }

    /// Valide la synthèse pour les délégués (BUL-152) : figée ensuite. Président seul.
    pub async fn valider_synthese_delegues_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        modifie_le_vu: DateTime<Utc>,
        maintenant: DateTime<Utc>,
    ) -> Result<SyntheseDelegueDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = self
            .exiger_seance(&mut tx, etab, actor, role, conseil, true, maintenant)
            .await?;
        if s.ctx.etat != "tenu" {
            return Err(conflit("la synthèse se valide une fois le conseil tenu"));
        }
        let (deja, modifie): (Option<DateTime<Utc>>, DateTime<Utc>) = sqlx::query_as(
            "SELECT valide_le, modifie_le FROM cns_synthese_delegues WHERE etablissement_id = $1 AND conseil_id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(conseil)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| conflit("aucune synthèse à valider"))?;
        if deja.is_some() {
            return Err(conflit("la synthèse est déjà validée"));
        }
        if modifie != modifie_le_vu {
            return Err(conflit(
                "la synthèse a changé depuis votre relecture : relisez-la avant de la valider",
            ));
        }
        let (texte,): (String,) = sqlx::query_as(
            "UPDATE cns_synthese_delegues SET valide_par = $3, valide_le = $4, modifie_par = $3, modifie_le = $4 \
              WHERE etablissement_id = $1 AND conseil_id = $2 RETURNING texte",
        )
        .bind(etab)
        .bind(conseil)
        .bind(actor)
        .bind(maintenant)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        publier(
            &mut tx,
            etab,
            types::CONSEILS_SYNTHESE_VALIDEE,
            AggregateKind::Conseil,
            conseil,
            None,
            json!({ "conseil_id": conseil }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(SyntheseDelegueDto {
            conseil_id: conseil,
            texte,
            valide_par: Some(actor),
            valide_le: Some(maintenant),
            modifie_le: maintenant,
        })
    }

    /// Lit la synthèse (acteurs de la séance).
    pub async fn lire_synthese_delegues_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<SyntheseDelegueDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exiger_seance(&mut tx, etab, actor, role, conseil, false, maintenant)
            .await?;
        let l: Option<(String, Option<Uuid>, Option<DateTime<Utc>>, DateTime<Utc>)> = sqlx::query_as(
            "SELECT texte, valide_par, valide_le, modifie_le FROM cns_synthese_delegues WHERE etablissement_id = $1 AND conseil_id = $2",
        )
        .bind(etab)
        .bind(conseil)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (texte, valide_par, valide_le, modifie_le) = l.ok_or_else(introuvable)?;
        Ok(SyntheseDelegueDto {
            conseil_id: conseil,
            texte,
            valide_par,
            valide_le,
            modifie_le,
        })
    }
}

/// Le texte cite-t-il un élève de la classe ? Mot entier, sans tenir compte de la casse, pour les noms et prénoms (et leurs
/// parties composées) d'au moins trois lettres.
pub(crate) fn cite_un_eleve(texte: &str, noms: &[(String, String)]) -> bool {
    let mots: std::collections::HashSet<String> = texte
        .split(|c: char| !c.is_alphanumeric())
        .filter(|m| !m.is_empty())
        .map(plier)
        .collect();
    noms.iter().any(|(nom, prenom)| {
        [nom, prenom].iter().any(|n| {
            n.split(|c: char| !c.is_alphanumeric())
                .map(plier)
                .any(|p| p.chars().count() >= 3 && mots.contains(&p))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::cite_un_eleve;

    #[test]
    fn detecte_les_noms_et_prenoms_d_eleves() {
        let classe = vec![
            ("Le Goff".to_string(), "Léa".to_string()),
            ("Martin".to_string(), "Hugo".to_string()),
        ];
        assert!(cite_un_eleve("Hugo a progressé", &classe));
        assert!(cite_un_eleve("la famille MARTIN", &classe));
        assert!(cite_un_eleve("le goff, absente", &classe));
        assert!(cite_un_eleve("Léa.", &classe));
        assert!(!cite_un_eleve(
            "Ambiance studieuse, classe motivée ; deux élèves en difficulté.",
            &classe
        ));
        assert!(
            !cite_un_eleve("Martinique et hugolien", &classe),
            "mots entiers seulement"
        );
        // Un « de » ou « le » dans un nom composé ne suffit pas (moins de trois lettres).
        assert!(!cite_un_eleve("le de la", &classe));
        assert!(
            cite_un_eleve("felicitations a Lea", &classe),
            "accents ignorés"
        );
        assert!(cite_un_eleve("HUGO", &classe));
        assert!(
            super::est_invisible('\u{200B}')
                && super::est_invisible('\u{00A0}')
                && !super::est_invisible(' ')
        );
    }
}
