//! ADM-38 : l'élève majeur (ou émancipé) choisit ce que ses parents continuent de voir
//! (`04_ADMINISTRATIF.md` C12, Q-A7 : maintenu jusqu'à son choix). Les payeurs ne changent pas.
//!
//! Il peut fermer une rubrique ouverte, et rouvrir seulement ce qu'**il** a fermé : une fermeture
//! posée par l'établissement ou une interdiction ne se lève jamais d'ici.

use super::*;
use crate::tenant_tx::TenantTx;
use ent_types::dossier_droits_parents::*;

use super::droits_parents::RUBRIQUES;

const MOTIF: &str = "choix de l'élève majeur";

#[derive(sqlx::FromRow)]
struct LigneParent {
    lien_id: Uuid,
    lien: String,
    nom: String,
    paie: bool,
    code: String,
    ouverte: bool,
    mien: bool,
}

/// Élève du compte, seulement s'il est majeur ou émancipé aujourd'hui.
async fn mon_eleve_majeur_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<Uuid, EntDbError> {
    let eleve: Option<Uuid> = sqlx::query_scalar(
        "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(user)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some(eleve) = eleve else {
        return Err(EntDbError::Forbidden);
    };
    if !crate::eleve_photo::majeur_ou_emancipe_tx(conn, etab, eleve, today_utc()).await? {
        return Err(EntDbError::Forbidden);
    }
    Ok(eleve)
}

/// Liens de responsabilité actifs de l'élève, hors lien avec lui-même et hors personne visée par
/// une interdiction (rien à régler, et rien à révéler).
async fn parents_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    user: Uuid,
) -> Result<Vec<MonParentDto>, EntDbError> {
    let codes: Vec<&str> = RUBRIQUES.iter().map(|(c, _)| *c).collect();
    let lignes: Vec<LigneParent> = sqlx::query_as(
        "SELECT l.id AS lien_id, l.lien, btrim(concat_ws(' ', p.prenom, p.nom)) AS nom,
                EXISTS (SELECT 1 FROM ent_eleve_payeur y
                         WHERE y.etablissement_id = l.etablissement_id AND y.eleve_id = l.eleve_id
                           AND y.personne_id = l.personne_id) AS paie,
                c.code,
                ent_lien_rubrique_ouverte(l.etablissement_id, l.eleve_id, l.id, l.personne_id, l.created_at,
                    l.autorite_parentale, c.code,
                    CASE c.code WHEN 'notes' THEN l.peut_voir_notes WHEN 'vie_scolaire' THEN l.peut_voir_vs ELSE true END) AS ouverte,
                COALESCE(d.decide_par = $3 AND NOT d.accorde
                         AND (c.code NOT IN ('notes','vie_scolaire') OR d.decide_le >= l.updated_at), false) AS mien
           FROM ent_eleve_lien l
           JOIN ent_personne p ON p.id = l.personne_id AND p.etablissement_id = l.etablissement_id
          CROSS JOIN unnest($4::text[]) AS c (code)
           LEFT JOIN ent_eleve_lien_droit d
                  ON d.etablissement_id = l.etablissement_id AND d.lien_id = l.id AND d.droit_code = c.code
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.suspendu_le IS NULL
            AND (l.date_fin IS NULL OR l.date_fin >= current_date)
            AND p.eleve_id IS DISTINCT FROM l.eleve_id
            AND NOT EXISTS (SELECT 1 FROM ent_lien_interdictions(l.etablissement_id, l.eleve_id, l.id, l.personne_id, l.created_at))
          ORDER BY nom, l.id",
    )
    .bind(etab)
    .bind(eleve)
    .bind(user)
    .bind(&codes)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut parents: Vec<MonParentDto> = Vec::new();
    for (code, libelle) in RUBRIQUES {
        for l in lignes.iter().filter(|l| l.code == code) {
            let r = MaRubriqueDto {
                code: code.into(),
                libelle: libelle.into(),
                ouverte: l.ouverte,
                modifiable: l.ouverte || l.mien,
            };
            match parents.iter_mut().find(|p| p.lien_id == l.lien_id) {
                Some(p) => p.rubriques.push(r),
                None => parents.push(MonParentDto {
                    lien_id: l.lien_id,
                    nom: l.nom.clone(),
                    lien: l.lien.clone(),
                    paie: l.paie,
                    rubriques: vec![r],
                }),
            }
        }
    }
    parents.sort_by(|a, b| a.nom.cmp(&b.nom));
    Ok(parents)
}

impl PgEnt {
    pub async fn mes_parents_for_user(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Vec<MonParentDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve = mon_eleve_majeur_tx(&mut tx, etab, user).await?;
        let l = parents_tx(&mut tx, etab, eleve, user).await?;
        commit(tx).await?;
        Ok(l)
    }

    pub async fn regler_mon_parent_for_user(
        &self,
        etab: Uuid,
        user: Uuid,
        lien: Uuid,
        body: &ReglerMonParentBody,
    ) -> Result<Vec<MonParentDto>, EntDbError> {
        if body.rubriques.is_empty() || body.rubriques.len() > RUBRIQUES.len() {
            return Err(invalide("aucune rubrique à régler"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve = mon_eleve_majeur_tx(&mut tx, etab, user).await?;
        sqlx::query("SELECT 1 FROM ent_eleve_lien WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(lien)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let parent = parents_tx(&mut tx, etab, eleve, user)
            .await?
            .into_iter()
            .find(|p| p.lien_id == lien)
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let mut changes = Vec::new();
        for r in &body.rubriques {
            let actuel = parent
                .rubriques
                .iter()
                .find(|x| x.code == r.code)
                .ok_or_else(|| invalide("rubrique inconnue"))?;
            if actuel.ouverte == r.ouverte {
                continue;
            }
            if !actuel.modifiable {
                return Err(EntDbError::ConflitDossier(
                    "cette fermeture a été décidée par l'établissement",
                ));
            }
            // La colonne du lien porte les notes et la vie scolaire. `updated_at` ne bouge pas :
            // il date les réglages de l'établissement (voir `mien`).
            let colonne = match r.code.as_str() {
                "notes" => Some("peut_voir_notes"),
                "vie_scolaire" => Some("peut_voir_vs"),
                _ => None,
            };
            if let Some(c) = colonne {
                sqlx::query(&format!(
                    "UPDATE ent_eleve_lien SET {c} = $3 WHERE etablissement_id = $1 AND id = $2"
                ))
                .bind(etab)
                .bind(lien)
                .bind(r.ouverte)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            sqlx::query(
                "INSERT INTO ent_eleve_lien_droit
                    (id, etablissement_id, lien_id, droit_code, accorde, motif, decide_par, decide_le)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,clock_timestamp())
                 ON CONFLICT (etablissement_id, lien_id, droit_code) DO UPDATE
                    SET accorde = EXCLUDED.accorde, motif = EXCLUDED.motif,
                        decide_par = EXCLUDED.decide_par, decide_le = EXCLUDED.decide_le",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(lien)
            .bind(&r.code)
            .bind(r.ouverte)
            .bind(MOTIF)
            .bind(user)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            changes.push(json!({ "code": r.code, "ouverte": r.ouverte }));
        }
        if !changes.is_empty() {
            journal_tx(
                &mut tx,
                etab,
                Some(eleve),
                "lien_rubriques_eleve_majeur",
                "L'élève majeur a changé ce qu'un responsable voit",
                json!({ "lien_id": lien, "rubriques": changes }),
                false,
                user,
            )
            .await?;
        }
        let l = parents_tx(&mut tx, etab, eleve, user).await?;
        commit(tx).await?;
        Ok(l)
    }
}
