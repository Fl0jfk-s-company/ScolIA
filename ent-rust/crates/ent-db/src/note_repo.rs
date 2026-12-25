use chrono::NaiveDate;
use domain_eleve::{
    Appreciation, Devoir, DomainError, NotePeriode, NotePeriodeStatut,
};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;
use crate::tenant_tx::TenantTx;

/// La fenêtre des appréciations de la classe de l'élève est-elle fermée ? Le statut de la période de notes est le minimum
/// de toutes les classes : il faut relire l'état de CETTE classe, verrouillé jusqu'à la fin de la transaction. Mêmes seuils
/// que la saisie V6 (matière : « appreciations_closes » ; générale : « conseil_tenu »). Sans ligne d'état : pas de refus.
pub async fn fenetre_appreciation_fermee_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    periode_note: Uuid,
    eleve: Uuid,
    par_matiere: bool,
) -> Result<bool, sqlx::Error> {
    let etat: Option<String> = sqlx::query_scalar(
        "SELECT e.etat FROM ent_note_periode np
           JOIN eva_periode_etat e
             ON e.etablissement_id = np.etablissement_id
            AND e.classe_id = eva_classe_rattachement(np.etablissement_id, $3, np.date_debut, np.date_fin)
            AND e.periode_id = ent_periode_de_note_pour_classe(np.etablissement_id, np.id, e.classe_id)
          WHERE np.etablissement_id = $1 AND np.id = $2
          FOR SHARE OF e",
    )
    .bind(etab)
    .bind(periode_note)
    .bind(eleve)
    .fetch_optional(conn)
    .await?;
    Ok(match etat.as_deref() {
        Some("appreciations_closes") => par_matiere,
        Some("conseil_tenu" | "close") => true,
        _ => false,
    })
}

#[derive(Debug, Clone)]
pub struct Note {
    pub id: Uuid,
    pub etablissement_id: Uuid,
    pub eleve_id: Uuid,
    pub matiere_id: Uuid,
    pub valeur: f64,
    pub sur: f64,
    pub date_note: NaiveDate,
    pub auteur_user_id: Uuid,
    pub libelle: Option<String>,
    pub devoir_id: Option<Uuid>,
    pub periode_id: Option<Uuid>,
}

#[derive(Debug, Clone)]
pub struct SaisirNote {
    pub etablissement_id: Uuid,
    pub eleve_id: Uuid,
    pub matiere_id: Uuid,
    pub valeur: f64,
    pub sur: f64,
    pub date_note: NaiveDate,
    pub auteur_user_id: Uuid,
    pub libelle: Option<String>,
    pub devoir_id: Option<Uuid>,
    pub periode_id: Option<Uuid>,
}

pub struct PgNoteRepo {
    pool: PgPool,
}

impl PgNoteRepo {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn insert_periode(&self, p: &NotePeriode) -> Result<(), DomainError> {
        let mut tx = TenantTx::begin(&self.pool, p.etablissement_id).await.map_err(map_sqlx)?;
        sqlx::query(
            r#"
            INSERT INTO ent_note_periode (
                id, etablissement_id, code, libelle, date_debut, date_fin, statut
            ) VALUES ($1,$2,$3,$4,$5,$6,$7)
            "#,
        )
        .bind(p.id)
        .bind(p.etablissement_id)
        .bind(&p.code)
        .bind(&p.libelle)
        .bind(p.date_debut)
        .bind(p.date_fin)
        .bind(p.statut.as_str())
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx)?;
        tx.commit().await.map_err(map_sqlx)?;
        Ok(())
    }

    pub async fn get_periode(
        &self,
        etablissement_id: Uuid,
        id: Uuid,
    ) -> Result<Option<NotePeriode>, DomainError> {
        let row = sqlx::query_as::<_, PeriodeRow>(
            r#"
            SELECT id, etablissement_id, code, libelle, date_debut, date_fin, statut
            FROM ent_note_periode_v
            WHERE etablissement_id = $1 AND id = $2
            "#,
        )
        .bind(etablissement_id)
        .bind(id)
        .fetch_optional(&mut *TenantTx::begin(&self.pool, etablissement_id).await.map_err(map_sqlx)?)
        .await
        .map_err(map_sqlx)?;
        Ok(row.map(PeriodeRow::into_periode))
    }

    pub async fn list_periodes(
        &self,
        etablissement_id: Uuid,
    ) -> Result<Vec<NotePeriode>, DomainError> {
        let rows = sqlx::query_as::<_, PeriodeRow>(
            r#"
            SELECT id, etablissement_id, code, libelle, date_debut, date_fin, statut
            FROM ent_note_periode_v
            WHERE etablissement_id = $1
            ORDER BY date_debut
            "#,
        )
        .bind(etablissement_id)
        .fetch_all(&mut *TenantTx::begin(&self.pool, etablissement_id).await.map_err(map_sqlx)?)
        .await
        .map_err(map_sqlx)?;
        Ok(rows.into_iter().map(PeriodeRow::into_periode).collect())
    }

    /// **Amorçage** (labo, tests) : écrit dans l'archive `ent_devoir_archive` ; `eva_reprendre_existant` la verse dans
    /// `eva_*`. Aucune route de production n'appelle cette voie (V3b : `ent_devoir` est une vue en lecture seule).
    pub async fn insert_devoir(&self, d: &Devoir) -> Result<(), DomainError> {
        let mut tx = TenantTx::begin(&self.pool, d.etablissement_id).await.map_err(map_sqlx)?;
        sqlx::query(
            r#"
            INSERT INTO ent_devoir_archive (
                id, etablissement_id, periode_id, matiere_id, classe, titre,
                date_devoir, coef, sur, created_by_user_id
            ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)
            "#,
        )
        .bind(d.id)
        .bind(d.etablissement_id)
        .bind(d.periode_id)
        .bind(d.matiere_id)
        .bind(&d.classe)
        .bind(&d.titre)
        .bind(d.date_devoir)
        .bind(d.coef)
        .bind(d.sur)
        .bind(d.created_by_user_id)
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx)?;
        tx.commit().await.map_err(map_sqlx)?;
        Ok(())
    }

    pub async fn get_devoir(
        &self,
        etablissement_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Devoir>, DomainError> {
        let row = sqlx::query_as::<_, DevoirRow>(
            r#"
            SELECT id, etablissement_id, periode_id, matiere_id, classe, titre,
                   date_devoir, coef, sur, created_by_user_id
            FROM ent_devoir
            WHERE etablissement_id = $1 AND id = $2
            "#,
        )
        .bind(etablissement_id)
        .bind(id)
        .fetch_optional(&mut *TenantTx::begin(&self.pool, etablissement_id).await.map_err(map_sqlx)?)
        .await
        .map_err(map_sqlx)?;
        Ok(row.map(DevoirRow::into_devoir))
    }

    /// Lit un devoir de l'**archive** (voie d'amorçage : le devoir n'est dans `eva_*` qu'après la reprise).
    pub async fn get_devoir_archive(
        &self,
        etablissement_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Devoir>, DomainError> {
        let row = sqlx::query_as::<_, DevoirRow>(
            r#"
            SELECT id, etablissement_id, periode_id, matiere_id, classe, titre,
                   date_devoir, coef, sur, created_by_user_id
            FROM ent_devoir_archive
            WHERE etablissement_id = $1 AND id = $2
            "#,
        )
        .bind(etablissement_id)
        .bind(id)
        .fetch_optional(&mut *TenantTx::begin(&self.pool, etablissement_id).await.map_err(map_sqlx)?)
        .await
        .map_err(map_sqlx)?;
        Ok(row.map(DevoirRow::into_devoir))
    }

    pub async fn list_devoirs_periode(
        &self,
        etablissement_id: Uuid,
        periode_id: Uuid,
        classe: Option<&str>,
    ) -> Result<Vec<Devoir>, DomainError> {
        let mut tx = TenantTx::begin(&self.pool, etablissement_id).await.map_err(map_sqlx)?;
        let rows = if let Some(c) = classe.map(str::trim).filter(|s| !s.is_empty()) {
            sqlx::query_as::<_, DevoirRow>(
                r#"
                SELECT id, etablissement_id, periode_id, matiere_id, classe, titre,
                       date_devoir, coef, sur, created_by_user_id
                FROM ent_devoir
                WHERE etablissement_id = $1 AND periode_id = $2
                  AND lower(classe) = lower($3)
                ORDER BY date_devoir DESC, titre
                "#,
            )
            .bind(etablissement_id)
            .bind(periode_id)
            .bind(c)
            .fetch_all(&mut *tx)
            .await
            .map_err(map_sqlx)?
        } else {
            sqlx::query_as::<_, DevoirRow>(
                r#"
                SELECT id, etablissement_id, periode_id, matiere_id, classe, titre,
                       date_devoir, coef, sur, created_by_user_id
                FROM ent_devoir
                WHERE etablissement_id = $1 AND periode_id = $2
                ORDER BY date_devoir DESC, titre
                "#,
            )
            .bind(etablissement_id)
            .bind(periode_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(map_sqlx)?
        };
        Ok(rows.into_iter().map(DevoirRow::into_devoir).collect())
    }

    /// **Amorçage** (labo, tests) : écrit dans l'archive `ent_note_archive` (voir `insert_devoir`).
    pub async fn insert(&self, n: &Note) -> Result<(), DomainError> {
        let mut tx = TenantTx::begin(&self.pool, n.etablissement_id).await.map_err(map_sqlx)?;
        sqlx::query(
            r#"
            INSERT INTO ent_note_archive (
                id, etablissement_id, eleve_id, matiere_id, valeur, sur,
                date_note, auteur_user_id, libelle, devoir_id, periode_id
            ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)
            "#,
        )
        .bind(n.id)
        .bind(n.etablissement_id)
        .bind(n.eleve_id)
        .bind(n.matiere_id)
        .bind(n.valeur)
        .bind(n.sur)
        .bind(n.date_note)
        .bind(n.auteur_user_id)
        .bind(&n.libelle)
        .bind(n.devoir_id)
        .bind(n.periode_id)
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx)?;
        tx.commit().await.map_err(map_sqlx)?;
        Ok(())
    }

    pub async fn list_for_eleve(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<Vec<Note>, DomainError> {
        let rows = sqlx::query_as::<_, NoteRow>(
            r#"
            SELECT id, etablissement_id, eleve_id, matiere_id, valeur, sur,
                   date_note, auteur_user_id, libelle, devoir_id, periode_id
            FROM ent_note n
            WHERE n.etablissement_id = $1 AND n.eleve_id = $2
              -- S2-7 : résultats non numériques et évaluations non publiées exclus
              -- des lectures historiques (la grille et le relevé les traitent).
              AND n.statut = 'note'
              AND NOT EXISTS (SELECT 1 FROM ent_devoir d
                               WHERE d.id = n.devoir_id AND d.etablissement_id = n.etablissement_id
                                 AND d.publication_explicite AND d.publie_le IS NULL)
            ORDER BY n.date_note DESC, n.created_at DESC
            "#,
        )
        .bind(etablissement_id)
        .bind(eleve_id)
        .fetch_all(&mut *TenantTx::begin(&self.pool, etablissement_id).await.map_err(map_sqlx)?)
        .await
        .map_err(map_sqlx)?;
        Ok(rows.into_iter().map(NoteRow::into_note).collect())
    }

    /// Upsert appréciation (matière ou générale) — une seule par clé.
    pub async fn upsert_appreciation(
        &self,
        a: &Appreciation,
    ) -> Result<Appreciation, DomainError> {
        let mut tx = TenantTx::begin(&self.pool, a.etablissement_id).await.map_err(map_sqlx)?;
        if fenetre_appreciation_fermee_tx(&mut tx, a.etablissement_id, a.periode_id, a.eleve_id, a.matiere_id.is_some())
            .await
            .map_err(map_sqlx)?
        {
            return Err(DomainError::NoteAppreciationPeriodeFermee);
        }
        let updated = if let Some(matiere_id) = a.matiere_id {
            sqlx::query_as::<_, AppreciationRow>(
                r#"
                UPDATE ent_note_appreciation SET
                    texte = $5,
                    auteur_user_id = $6,
                    updated_at = now()
                WHERE etablissement_id = $1 AND periode_id = $2
                  AND eleve_id = $3 AND matiere_id = $4
                RETURNING id, etablissement_id, periode_id, eleve_id, matiere_id,
                          texte, auteur_user_id
                "#,
            )
            .bind(a.etablissement_id)
            .bind(a.periode_id)
            .bind(a.eleve_id)
            .bind(matiere_id)
            .bind(&a.texte)
            .bind(a.auteur_user_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(map_sqlx)?
        } else {
            sqlx::query_as::<_, AppreciationRow>(
                r#"
                UPDATE ent_note_appreciation SET
                    texte = $4,
                    auteur_user_id = $5,
                    updated_at = now()
                WHERE etablissement_id = $1 AND periode_id = $2
                  AND eleve_id = $3 AND matiere_id IS NULL
                RETURNING id, etablissement_id, periode_id, eleve_id, matiere_id,
                          texte, auteur_user_id
                "#,
            )
            .bind(a.etablissement_id)
            .bind(a.periode_id)
            .bind(a.eleve_id)
            .bind(&a.texte)
            .bind(a.auteur_user_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(map_sqlx)?
        };
        if let Some(row) = updated {
            tx.commit().await.map_err(map_sqlx)?;
            return Ok(row.into_appreciation());
        }
        sqlx::query(
            r#"
            INSERT INTO ent_note_appreciation (
                id, etablissement_id, periode_id, eleve_id, matiere_id,
                texte, auteur_user_id, created_at, updated_at
            ) VALUES ($1,$2,$3,$4,$5,$6,$7, now(), now())
            "#,
        )
        .bind(a.id)
        .bind(a.etablissement_id)
        .bind(a.periode_id)
        .bind(a.eleve_id)
        .bind(a.matiere_id)
        .bind(&a.texte)
        .bind(a.auteur_user_id)
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx)?;
        tx.commit().await.map_err(map_sqlx)?;
        Ok(a.clone())
    }

    pub async fn list_appreciations_eleve(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        periode_id: Option<Uuid>,
    ) -> Result<Vec<Appreciation>, DomainError> {
        let mut tx = TenantTx::begin(&self.pool, etablissement_id).await.map_err(map_sqlx)?;
        let rows = if let Some(pid) = periode_id {
            sqlx::query_as::<_, AppreciationRow>(
                r#"
                SELECT id, etablissement_id, periode_id, eleve_id, matiere_id,
                       texte, auteur_user_id
                FROM ent_note_appreciation
                WHERE etablissement_id = $1 AND eleve_id = $2 AND periode_id = $3
                ORDER BY matiere_id NULLS FIRST, updated_at DESC
                "#,
            )
            .bind(etablissement_id)
            .bind(eleve_id)
            .bind(pid)
            .fetch_all(&mut *tx)
            .await
            .map_err(map_sqlx)?
        } else {
            sqlx::query_as::<_, AppreciationRow>(
                r#"
                SELECT id, etablissement_id, periode_id, eleve_id, matiere_id,
                       texte, auteur_user_id
                FROM ent_note_appreciation
                WHERE etablissement_id = $1 AND eleve_id = $2
                ORDER BY periode_id, matiere_id NULLS FIRST, updated_at DESC
                "#,
            )
            .bind(etablissement_id)
            .bind(eleve_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(map_sqlx)?
        };
        Ok(rows
            .into_iter()
            .map(AppreciationRow::into_appreciation)
            .collect())
    }
}

#[derive(Debug, sqlx::FromRow)]
struct PeriodeRow {
    id: Uuid,
    etablissement_id: Uuid,
    code: String,
    libelle: String,
    date_debut: NaiveDate,
    date_fin: NaiveDate,
    statut: String,
}

impl PeriodeRow {
    fn into_periode(self) -> NotePeriode {
        NotePeriode {
            id: self.id,
            etablissement_id: self.etablissement_id,
            code: self.code,
            libelle: self.libelle,
            date_debut: self.date_debut,
            date_fin: self.date_fin,
            statut: NotePeriodeStatut::parse(&self.statut)
                .unwrap_or(NotePeriodeStatut::Ouverte),
        }
    }
}

#[derive(Debug, sqlx::FromRow)]
struct DevoirRow {
    id: Uuid,
    etablissement_id: Uuid,
    periode_id: Uuid,
    matiere_id: Uuid,
    classe: String,
    titre: String,
    date_devoir: NaiveDate,
    coef: f64,
    sur: f64,
    created_by_user_id: Option<Uuid>,
}

impl DevoirRow {
    fn into_devoir(self) -> Devoir {
        Devoir {
            id: self.id,
            etablissement_id: self.etablissement_id,
            periode_id: self.periode_id,
            matiere_id: self.matiere_id,
            classe: self.classe,
            titre: self.titre,
            date_devoir: self.date_devoir,
            coef: self.coef,
            sur: self.sur,
            created_by_user_id: self.created_by_user_id,
        }
    }
}

#[derive(Debug, sqlx::FromRow)]
struct NoteRow {
    id: Uuid,
    etablissement_id: Uuid,
    eleve_id: Uuid,
    matiere_id: Uuid,
    valeur: f64,
    sur: f64,
    date_note: NaiveDate,
    auteur_user_id: Uuid,
    libelle: Option<String>,
    devoir_id: Option<Uuid>,
    periode_id: Option<Uuid>,
}

impl NoteRow {
    fn into_note(self) -> Note {
        Note {
            id: self.id,
            etablissement_id: self.etablissement_id,
            eleve_id: self.eleve_id,
            matiere_id: self.matiere_id,
            valeur: self.valeur,
            sur: self.sur,
            date_note: self.date_note,
            auteur_user_id: self.auteur_user_id,
            libelle: self.libelle,
            devoir_id: self.devoir_id,
            periode_id: self.periode_id,
        }
    }
}

#[derive(Debug, sqlx::FromRow)]
struct AppreciationRow {
    id: Uuid,
    etablissement_id: Uuid,
    periode_id: Uuid,
    eleve_id: Uuid,
    matiere_id: Option<Uuid>,
    texte: String,
    auteur_user_id: Uuid,
}

impl AppreciationRow {
    fn into_appreciation(self) -> Appreciation {
        Appreciation {
            id: self.id,
            etablissement_id: self.etablissement_id,
            periode_id: self.periode_id,
            eleve_id: self.eleve_id,
            matiere_id: self.matiere_id,
            texte: self.texte,
            auteur_user_id: self.auteur_user_id,
        }
    }
}

fn map_sqlx(err: sqlx::Error) -> DomainError {
    crate::pg_err::map_sqlx("note_repo", err)
}
