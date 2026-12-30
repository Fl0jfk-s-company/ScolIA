//! Socle 47 (pilotage), §24.2 : les événements métier marquent « à recalculer » les indicateurs du domaine touché pour les périodes
//! en cours ou déjà closes qui contiennent le jour de l'événement. Le passage quotidien traite la file (`pil_a_recalculer`).

use crate::outbox::{Consommateur, EvenementDistribue, FutureTraitement};
use ent_events::types;
use sqlx::PgConnection;
use std::sync::Arc;

pub fn consommateurs_pilotage() -> Vec<Arc<dyn Consommateur>> {
    vec![Arc::new(Recalcul)]
}

struct Recalcul;

/// Domaines du catalogue qu'un événement fait bouger.
pub(crate) fn domaines_touches(type_evenement: &str) -> &'static [&'static str] {
    match type_evenement {
        types::ELEVE_ABSENCE_DECLARED
        | types::ELEVE_ABSENCE_JUSTIFIED
        | types::ELEVE_ABSENCE_REFUSED
        | types::ELEVE_ABSENCE_ANNULEE_PRESENT
        | types::RETARD_DECLARE
        | types::APPEL_CLOSED => &["assiduite"],
        types::INSCRIPTION_VALIDEE
        | types::INSCRIPTION_DESISTEMENT
        | types::INSCRIPTION_VALIDATION_ANNULEE => &["inscriptions", "effectifs"],
        types::ELEVE_CREATED | types::ELEVE_STATUS_CHANGED | types::ELEVE_SORTIE => {
            &["effectifs", "structure"]
        }
        _ => &[],
    }
}

impl Consommateur for Recalcul {
    fn nom(&self) -> &'static str {
        "pilotage.recalcul"
    }

    fn types(&self) -> &'static [&'static str] {
        &[
            types::ELEVE_ABSENCE_DECLARED,
            types::ELEVE_ABSENCE_JUSTIFIED,
            types::ELEVE_ABSENCE_REFUSED,
            types::ELEVE_ABSENCE_ANNULEE_PRESENT,
            types::RETARD_DECLARE,
            types::APPEL_CLOSED,
            types::INSCRIPTION_VALIDEE,
            types::INSCRIPTION_DESISTEMENT,
            types::INSCRIPTION_VALIDATION_ANNULEE,
            types::ELEVE_CREATED,
            types::ELEVE_STATUS_CHANGED,
            types::ELEVE_SORTIE,
        ]
    }

    fn traiter<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        evt: &'a EvenementDistribue,
    ) -> FutureTraitement<'a> {
        Box::pin(async move { marquer(tx, evt).await })
    }
}

async fn marquer(tx: &mut PgConnection, evt: &EvenementDistribue) -> Result<(), String> {
    let etab = evt.etablissement_id();
    let e = evt.event();
    let domaines = domaines_touches(&e.type_name);
    if domaines.is_empty() {
        return Ok(());
    }
    sqlx::query("SELECT set_config('app.etablissement_id', $1, true)")
        .bind(etab.to_string())
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    // Jour métier porté par l'événement s'il en a un (absence saisie après coup), sinon jour de publication.
    let jour = ["debut", "date", "date_effet"]
        .iter()
        .find_map(|c| e.payload.get(*c).and_then(|v| v.as_str()))
        .and_then(|s| s.get(..10))
        .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
        .unwrap_or_else(|| domain_eleve::horloge::date_paris(e.created_at));
    // Seulement les indicateurs que le passage quotidien sait recalculer : les autres resteraient dans la file.
    let calculables: Vec<&str> = crate::pilotage_pi4::INDICATEURS_PI4
        .iter()
        .map(|(c, _)| *c)
        .collect();
    sqlx::query(
        "INSERT INTO pil_a_recalculer (etablissement_id, indicateur_code, periode_id)
         SELECT p.etablissement_id, i.code, p.id
           FROM pil_periode p JOIN ref_pil_indicateur i ON i.domaine_code = ANY($3)
          WHERE p.etablissement_id = $1 AND $2 BETWEEN p.debut AND p.fin AND i.code = ANY($4)
         ON CONFLICT (etablissement_id, indicateur_code, periode_id) DO NOTHING",
    )
    .bind(etab)
    .bind(jour)
    .bind(domaines)
    .bind(&calculables)
    .execute(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_type_ecoute_touche_un_domaine() {
        for t in Recalcul.types() {
            assert!(!domaines_touches(t).is_empty(), "{t}");
        }
        assert!(domaines_touches("autre.chose").is_empty());
    }
}
