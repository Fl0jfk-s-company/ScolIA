//! Droits des parents, lien par lien et rubrique par rubrique (`04_DROITS_DES_PARENTS.md`, D-342).
//!
//! * Tout est ouvert par défaut. `ent_eleve_lien_droit` ne garde que les écarts ; `ent_lien_rubrique_ouverte` (migration 6455)
//!   est la seule règle, lue par la vue `ent_eleve_lien_rubrique`.
//! * Hors interdiction, les notes et la vie scolaire restent portées par les colonnes `peut_voir_*` du lien : une seule vérité.
//! * Un responsable visé par une interdiction n'a rien, sauf une rubrique rouverte depuis. Il faut alors aussi le droit
//!   `remise.interdire`. Impossible sous interdiction de communication, ordonnance de protection ou sans autorité parentale.
//! * L'argent n'est pas une rubrique : il suit le payeur.

use super::*;
use crate::tenant_tx::TenantTx;
use ent_types::dossier_droits_parents::*;

/// (code, libellé), dans l'ordre d'affichage. Mêmes codes que la contrainte et la vue de la migration 6455.
pub const RUBRIQUES: [(&str, &str); 9] = [
    ("notes", "Notes, bulletins et compétences"),
    ("vie_scolaire", "Vie scolaire"),
    ("emploi_du_temps", "Emploi du temps"),
    ("cahier", "Cahier de textes"),
    ("messagerie", "Messagerie"),
    ("annonces", "Annonces"),
    ("rendez_vous", "Rendez-vous et rencontres"),
    ("documents", "Documents"),
    ("activites", "Activités, sorties et voyages"),
];

/// Un lien et ce qui le vise aujourd'hui.
#[derive(sqlx::FromRow)]
struct EtatLien {
    eleve_id: Uuid,
    interdit: bool,
    verrouille: bool,
    a_soi: bool,
}

async fn etat_lien_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    lien: Uuid,
    acteur: Uuid,
) -> Result<EtatLien, EntDbError> {
    sqlx::query_as::<_, EtatLien>(
        "SELECT l.eleve_id, x.interdit, x.interdit AND (x.ferme OR NOT l.autorite_parentale) AS verrouille,
                EXISTS (SELECT 1 FROM ent_personne p
                         WHERE p.etablissement_id = l.etablissement_id AND p.id = l.personne_id AND p.user_id = $3) AS a_soi
           FROM ent_eleve_lien l
          CROSS JOIN LATERAL (
                SELECT count(*) > 0 AS interdit,
                       COALESCE(bool_or('communication' = ANY (i.objet) OR i.fondement = 'ordonnance_protection'), false) AS ferme
                  FROM ent_lien_interdictions(l.etablissement_id, l.eleve_id, l.id, l.personne_id, l.created_at) i) x
          WHERE l.etablissement_id = $1 AND l.id = $2
            FOR UPDATE OF l",
    )
    .bind(etab)
    .bind(lien)
    .bind(acteur)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or(EntDbError::Domain(DomainError::NotFound))
}

async fn rubriques_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    lien: Uuid,
    e: &EtatLien,
) -> Result<RubriquesLienDto, EntDbError> {
    let codes: Vec<&str> = RUBRIQUES.iter().map(|(c, _)| *c).collect();
    let lignes: Vec<(String, bool, Option<String>, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT c.code,
                l.suspendu_le IS NULL AND ent_lien_rubrique_ouverte(l.etablissement_id, l.eleve_id, l.id, l.personne_id, l.created_at, l.autorite_parentale, c.code,
                    CASE c.code WHEN 'notes' THEN l.peut_voir_notes WHEN 'vie_scolaire' THEN l.peut_voir_vs ELSE true END),
                d.motif, d.decide_le
           FROM ent_eleve_lien l
          CROSS JOIN unnest($3::text[]) AS c (code)
           LEFT JOIN ent_eleve_lien_droit d
                  ON d.etablissement_id = l.etablissement_id AND d.lien_id = l.id AND d.droit_code = c.code
          WHERE l.etablissement_id = $1 AND l.id = $2",
    )
    .bind(etab)
    .bind(lien)
    .bind(&codes)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut rubriques = Vec::with_capacity(RUBRIQUES.len());
    for (code, libelle) in RUBRIQUES {
        let (_, ouverte, motif, decide_le) = lignes
            .iter()
            .find(|l| l.0 == code)
            .cloned()
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        rubriques.push(RubriqueLienDto {
            code: code.into(),
            libelle: libelle.into(),
            ouverte,
            motif,
            decide_le,
        });
    }
    Ok(RubriquesLienDto {
        lien_id: lien,
        interdit: e.interdit,
        verrouille: e.verrouille,
        rubriques,
    })
}

impl PgEnt {
    /// Ce qu'un responsable obtient, rubrique par rubrique (`liens.juridique.gerer`).
    pub async fn rubriques_lien_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lien: Uuid,
    ) -> Result<RubriquesLienDto, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::LiensJuridiqueGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = etat_lien_tx(&mut tx, etab, lien, actor).await?;
        self.exiger_pas_de_conflit(etab, actor, role, e.eleve_id)
            .await?;
        let dto = rubriques_tx(&mut tx, etab, lien, &e).await?;
        commit(tx).await?;
        Ok(dto)
    }

    /// Ouvre ou ferme des rubriques à un responsable. Motif obligatoire, trace au journal, invisible des familles.
    pub async fn regler_rubriques_lien_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lien: Uuid,
        body: &ReglerRubriquesBody,
    ) -> Result<RubriquesLienDto, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::LiensJuridiqueGerer)
            .await?;
        let motif = body.motif.trim();
        if motif.is_empty() || motif.chars().count() > 300 {
            return Err(invalide("motif obligatoire (300 caractères au plus)"));
        }
        if body.rubriques.is_empty() {
            return Err(invalide("aucune rubrique à régler"));
        }
        let mut vues = std::collections::HashSet::new();
        for r in &body.rubriques {
            if !RUBRIQUES.iter().any(|(c, _)| *c == r.code) {
                return Err(invalide("rubrique inconnue"));
            }
            if !vues.insert(r.code.as_str()) {
                return Err(invalide("rubrique citée deux fois"));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = etat_lien_tx(&mut tx, etab, lien, actor).await?;
        self.exiger_pas_de_conflit(etab, actor, role, e.eleve_id)
            .await?;
        if e.a_soi {
            return Err(EntDbError::ConflitDossier(
                "personne ne règle ses propres droits de parent",
            ));
        }
        if e.interdit {
            self.dossier_exiger_action(etab, actor, role, Action::RemiseInterdire)
                .await?;
            if e.verrouille && body.rubriques.iter().any(|r| r.ouverte) {
                return Err(EntDbError::ConflitDossier(
                    "réouverture impossible : interdiction de communication, ordonnance de protection ou absence d'autorité parentale",
                ));
            }
        }
        for r in &body.rubriques {
            // Hors interdiction, les notes et la vie scolaire sont portées par la colonne du lien. Sous interdiction, seul le
            // choix propre à l'interdiction change : la levée rend le réglage d'avant.
            let colonne = match r.code.as_str() {
                "notes" => Some("peut_voir_notes"),
                "vie_scolaire" => Some("peut_voir_vs"),
                _ => None,
            }
            .filter(|_| !e.interdit);
            if let Some(c) = colonne {
                sqlx::query(&format!(
                    "UPDATE ent_eleve_lien SET {c} = $3, updated_at = now() WHERE etablissement_id = $1 AND id = $2"
                ))
                .bind(etab)
                .bind(lien)
                .bind(r.ouverte)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            sqlx::query(
                "INSERT INTO ent_eleve_lien_droit AS d
                    (id, etablissement_id, lien_id, droit_code, accorde, sous_interdiction, sous_interdiction_le, motif, decide_par)
                 VALUES ($1, $2, $3, $4, $5 OR $6 OR $7, CASE WHEN $6 THEN $5 END, CASE WHEN $6 THEN clock_timestamp() END, $8, $9)
                 ON CONFLICT (etablissement_id, lien_id, droit_code) DO UPDATE
                    SET accorde = CASE WHEN $6 THEN d.accorde ELSE EXCLUDED.accorde END,
                        sous_interdiction = CASE WHEN $6 THEN EXCLUDED.sous_interdiction ELSE d.sous_interdiction END,
                        sous_interdiction_le = CASE WHEN $6 THEN EXCLUDED.sous_interdiction_le ELSE d.sous_interdiction_le END,
                        motif = EXCLUDED.motif, decide_par = EXCLUDED.decide_par, decide_le = clock_timestamp()",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(lien)
            .bind(&r.code)
            .bind(r.ouverte)
            .bind(e.interdit)
            .bind(colonne.is_some())
            .bind(motif)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        journal_tx(
            &mut tx,
            etab,
            Some(e.eleve_id),
            "lien_rubriques",
            "Rubriques ouvertes ou fermées à un responsable",
            json!({ "lien_id": lien, "rubriques": body.rubriques }),
            false,
            actor,
        )
        .await?;
        let dto = rubriques_tx(&mut tx, etab, lien, &e).await?;
        commit(tx).await?;
        Ok(dto)
    }
}

/// Motif des fermetures posées par l'import : elles ne sont pas une décision de l'établissement et
/// n'empêchent ni de retirer le lien ni de fusionner la fiche. Un réglage humain le remplace.
pub const MOTIF_DROITS_FERMES_IMPORT: &str = "contact non légal repris par import";

/// Ferme à un lien les rubriques ouvertes par défaut (les notes et la vie scolaire sont portées
/// par les colonnes du lien). Sans effet sur un réglage déjà posé.
pub(crate) async fn fermer_rubriques_tx(
    conn: &mut sqlx::PgConnection,
    etab: uuid::Uuid,
    lien_id: uuid::Uuid,
    motif: &str,
    decide_par: uuid::Uuid,
) -> Result<(), crate::service::EntDbError> {
    for code in [
        "emploi_du_temps",
        "cahier",
        "messagerie",
        "annonces",
        "rendez_vous",
        "documents",
        "activites",
    ] {
        sqlx::query(
            "INSERT INTO ent_eleve_lien_droit (id, etablissement_id, lien_id, droit_code, accorde, motif, decide_par)
             VALUES ($1,$2,$3,$4,false,$5,$6) ON CONFLICT (etablissement_id, lien_id, droit_code) DO NOTHING",
        )
        .bind(uuid::Uuid::new_v4())
        .bind(etab)
        .bind(lien_id)
        .bind(code)
        .bind(motif)
        .bind(decide_par)
        .execute(&mut *conn)
        .await
        .map_err(|e| {
            crate::service::EntDbError::Domain(crate::pg_err::map_sqlx("droits_parents", e))
        })?;
    }
    Ok(())
}
