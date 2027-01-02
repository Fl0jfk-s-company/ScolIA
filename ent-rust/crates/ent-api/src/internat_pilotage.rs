//! Routes du socle 41, lot I12 « Pilotage et conformité » : registre des élèves internes (INT-235) et indicateurs
//! agrégés (INT-230 à INT-232). L'établissement et l'acteur viennent de la session ; `ent-db` vérifie les droits
//! (registre : direction ; indicateurs : `internat.lire`). **Aucune route sans session** ; aucune réponse en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_types::internat_pilotage::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::{attachment_response, map_db};
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/internat/registre", get(registres).post(produire))
        .route("/internat/registre/{id}", get(registre))
        .route("/internat/registre/{id}/csv", get(registre_csv))
        .route("/internat/indicateurs", get(indicateurs))
        .route("/internat/indicateurs/csv", get(indicateurs_csv))
        .route("/internat/purges", get(purges_apercu))
        .route("/internat/purges/{categorie}", axum::routing::post(purger))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: Response) -> Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

#[derive(Debug, Deserialize)]
struct Periode {
    du: NaiveDate,
    au: NaiveDate,
}

fn csv_indicateurs(i: &IndicateursInternatDto) -> String {
    let delai = i.delai_moyen_cloture_min.map(|m| m.to_string()).unwrap_or_default();
    let mut t = format!("\u{feff}Indicateur;Valeur\r\nDu;{}\r\nAu;{}\r\n", date(Some(i.du)), date(Some(i.au)));
    for (libelle, valeur) in [
        ("Internes", i.internes.to_string()),
        ("Lits", i.lits.to_string()),
        ("Lits occupés", i.lits_occupes.to_string()),
        ("Appels ouverts", i.appels_ouverts.to_string()),
        ("Appels validés", i.appels_valides.to_string()),
        ("Absences constatées", i.absences_constatees.to_string()),
        ("Cas ouverts", i.cas_ouverts.to_string()),
        ("Cas clos", i.cas_clos.to_string()),
        ("Délai moyen de clôture (minutes)", delai),
        ("Événements", i.evenements.to_string()),
        ("Événements critiques", i.evenements_critiques.to_string()),
        ("Exercices", i.exercices.to_string()),
        ("Exercices de nuit", i.exercices_de_nuit.to_string()),
    ] {
        t.push_str(&format!("{libelle};{valeur}\r\n"));
    }
    t
}

async fn indicateurs_csv(State(s): State<AppState>, se: EntSession, Query(q): Query<Periode>) -> Res<Response> {
    let i = s
        .ent
        .exporter_indicateurs_internat_a(se.etablissement_id, se.user_id, &se.role, q.du, q.au, Utc::now())
        .await
        .map_err(map_db)?;
    attachment_response(csv_indicateurs(&i).into_bytes(), "internat-statistiques.csv", "text/csv; charset=utf-8")
}

/// INT-237 : ce qui est échu (rien n'est détruit).
async fn purges_apercu(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<PurgeInternatDto>>> {
    Ok(Json(s.ent.internat_purges_apercu_a(se.etablissement_id, se.user_id, &se.role, Utc::now()).await.map_err(map_db)?))
}

/// INT-237 : la purge d'une catégorie, demandée par une personne.
async fn purger(State(s): State<AppState>, se: EntSession, Path(categorie): Path<String>) -> Res<Json<PurgeInternatDto>> {
    Ok(Json(s.ent.internat_purger_a(se.etablissement_id, se.user_id, &se.role, &categorie, Utc::now()).await.map_err(map_db)?))
}

async fn registres(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<RegistreInternesDto>>> {
    Ok(Json(
        s.ent
            .lister_registres_internes_a(se.etablissement_id, se.user_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn produire(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<RegistreProduireDto>,
) -> Res<(StatusCode, Json<RegistreDetailDto>)> {
    let au_date = match b.au_date {
        Some(d) => d,
        None => s
            .ent
            .nuit_courante_internat(se.etablissement_id)
            .await
            .map_err(map_db)?,
    };
    let r = s
        .ent
        .produire_registre_internes_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            au_date,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

async fn registre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RegistreDetailDto>> {
    Ok(Json(
        s.ent
            .lire_registre_internes_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

/// Cellule CSV : entre guillemets, et jamais interprétée comme une formule par un tableur.
fn cellule(v: &str) -> String {
    let neutre = if v.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{v}")
    } else {
        v.to_string()
    };
    format!("\"{}\"", neutre.replace('"', "\"\""))
}

fn date(d: Option<NaiveDate>) -> String {
    d.map(|d| d.format("%d/%m/%Y").to_string())
        .unwrap_or_default()
}

fn csv(r: &RegistreDetailDto) -> String {
    let mut t =
        String::from("\u{feff}Nom;Prénom;Naissance;Sexe;Adresse;Responsables;Entrée;Sortie\r\n");
    for l in &r.lignes {
        let champs = [
            cellule(&l.nom),
            cellule(&l.prenom),
            cellule(&date(l.date_naissance)),
            cellule(l.sexe.as_deref().unwrap_or("")),
            cellule(&l.adresse),
            cellule(&l.responsables),
            cellule(&date(Some(l.entree))),
            cellule(&date(l.sortie)),
        ];
        t.push_str(&champs.join(";"));
        t.push_str("\r\n");
    }
    t
}

async fn registre_csv(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Response> {
    let r = s
        .ent
        .lire_registre_internes_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    attachment_response(
        csv(&r).into_bytes(),
        "registre-internes.csv",
        "text/csv; charset=utf-8",
    )
}

async fn indicateurs(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Periode>,
) -> Res<Json<IndicateursInternatDto>> {
    Ok(Json(
        s.ent
            .indicateurs_internat_a(se.etablissement_id, se.user_id, &se.role, q.du, q.au)
            .await
            .map_err(map_db)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_csv_neutralise_les_formules_et_les_guillemets() {
        assert_eq!(cellule("=1+1"), "\"'=1+1\"");
        assert_eq!(cellule("a \"b\""), "\"a \"\"b\"\"\"");
        assert_eq!(cellule("Martin"), "\"Martin\"");
    }
}
