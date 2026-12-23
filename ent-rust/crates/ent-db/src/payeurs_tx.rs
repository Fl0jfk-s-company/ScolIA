//! Garde commune à tout changement de payeur (`04_DROITS_DES_PARENTS.md` §4, migration 6456) : ce que paie chaque lien est noté
//! avant, et le compte doit rester lisible de tous ses payeurs après. Dans la transaction de l'appelant.

use crate::EntDbError;
use sqlx::PgConnection;
use uuid::Uuid;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(crate::pg_err::map_sqlx("payeurs", e))
}

/// Un compte de foyer se lit en entier. Un autre payeur de ce foyer, qui ne paie pas pour cet enfant, verrait donc ses factures,
/// et inversement : la direction doit dire qui paie seul, ou accorder le partage. Un payeur invité qui n'a pas encore confirmé son
/// lien avec l'enfant compte comme payeur : les deux parents confirment rarement en même temps.
pub async fn compte_mele_tx(conn: &mut PgConnection, etab: Uuid, eleve: Uuid) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "WITH payeurs AS (
            SELECT l.eleve_id, l.personne_id, l.foyer_id AS vie,
                   ent_lien_debiteur(l.etablissement_id, l.id, l.foyer_id) AS debiteur
              FROM ent_eleve_lien_actif l
             WHERE l.etablissement_id = $1 AND l.est_payeur AND l.foyer_id IS NOT NULL)
         SELECT EXISTS (
            SELECT 1 FROM payeurs a JOIN payeurs b ON b.debiteur = a.debiteur AND b.personne_id <> a.personne_id
             WHERE (a.eleve_id = $2) <> (b.eleve_id = $2)
               -- `b` lit les factures de l'enfant de `a` sans en être payeur ni destinataire du partage.
               AND NOT EXISTS (SELECT 1 FROM payeurs m
                                WHERE m.personne_id = b.personne_id AND m.eleve_id = a.eleve_id AND m.debiteur = a.debiteur)
               AND NOT EXISTS (SELECT 1 FROM ent_eleve_lien_actif s
                                 JOIN ent_eleve_lien_finance f ON f.etablissement_id = s.etablissement_id AND f.lien_id = s.id
                                WHERE s.etablissement_id = $1 AND s.personne_id = b.personne_id AND s.eleve_id = a.eleve_id
                                  AND s.foyer_id = a.vie AND f.partage_finances)
               AND NOT EXISTS (SELECT 1 FROM ent_lien_attente t
                                WHERE t.etablissement_id = $1 AND t.statut = 'en_attente' AND t.est_payeur
                                  AND t.personne_id = b.personne_id AND t.eleve_id = a.eleve_id AND t.foyer_id = a.debiteur))",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

/// À appeler avant un changement de payeur : note les comptes que paient les liens de l'enfant, et les rend.
pub async fn avant_payeurs_tx(conn: &mut PgConnection, etab: Uuid, eleve: Uuid) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "WITH c AS (
            SELECT l.id, ent_lien_debiteur(l.etablissement_id, l.id, l.foyer_id) AS foyer_id FROM ent_eleve_lien l
             WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.est_payeur AND l.foyer_id IS NOT NULL
         ), n AS (
            INSERT INTO ent_eleve_lien_ancien_compte (lien_id, etablissement_id, foyer_id)
            SELECT c.id, $1, c.foyer_id FROM c ON CONFLICT DO NOTHING)
         SELECT DISTINCT foyer_id FROM c",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

/// À appeler après : `avant` est ce qu'a rendu [`avant_payeurs_tx`]. Un partage accordé ne vaut pas pour un compte apparu ensuite :
/// si la demande ne redit pas les partages, celui d'un foyer qui gagne un compte se referme. Puis le compte doit être lisible de tous.
pub async fn apres_payeurs_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    avant: &[Uuid],
    partages_redits: bool,
) -> Result<(), EntDbError> {
    if !partages_redits {
        sqlx::query(
            "DELETE FROM ent_eleve_lien_finance f USING ent_eleve_lien s
              WHERE f.etablissement_id = $1 AND f.partage_finances AND s.etablissement_id = $1 AND s.id = f.lien_id
                AND s.eleve_id = $2
                AND EXISTS (SELECT 1 FROM ent_eleve_lien l
                             WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.est_payeur AND l.foyer_id = s.foyer_id
                               AND ent_lien_debiteur(l.etablissement_id, l.id, l.foyer_id) <> ALL ($3))",
        )
        .bind(etab)
        .bind(eleve)
        .bind(avant)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    if compte_mele_tx(conn, etab, eleve).await? {
        return Err(EntDbError::ConflitDossier(
            "une personne de ce foyer paie pour un enfant et pas pour un autre : elle verrait toutes les factures du foyer. \
             Indiquez qui paie seul, ou partagez les données financières",
        ));
    }
    Ok(())
}
