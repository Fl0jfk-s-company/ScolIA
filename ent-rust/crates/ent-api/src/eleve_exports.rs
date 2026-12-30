//! Exports nominatifs : liste des élèves (E11), responsables et étiquettes (A14), réversibilité d'un élève.
//! Droits, masquage et trace : `ent_db::eleve_exports` ; ici, HTTP seulement.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use ent_db::eleve_exports::FiltreExport;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::{attachment_response_dyn, map_db};
use crate::AppState;

type Res = Result<Response, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/eleves/export.csv", get(eleves))
        .route("/eleves/export-responsables.csv", get(responsables))
        .route("/eleves/{id}/reversibilite.json", get(reversibilite))
}

#[derive(Debug, Deserialize)]
struct Filtre {
    classe: Option<String>,
    statut: Option<String>,
    #[serde(default)]
    avec_proteges: bool,
    /// Responsables : une étiquette par adresse au lieu de la liste.
    #[serde(default)]
    etiquettes: bool,
}

impl Filtre {
    fn export(&self) -> FiltreExport {
        FiltreExport {
            classe: self.classe.clone(),
            statut: self.statut.clone(),
            avec_proteges: self.avec_proteges,
        }
    }
}

const CSV: &str = "text/csv; charset=utf-8";

async fn eleves(State(st): State<AppState>, s: EntSession, Query(q): Query<Filtre>) -> Res {
    s.require_staff()?;
    let e = st
        .ent
        .exporter_eleves_pour_acteur(&s.role, s.etablissement_id, s.user_id, &q.export())
        .await
        .map_err(map_db)?;
    attachment_response_dyn(e.contenu, &e.nom, CSV)
}

async fn responsables(State(st): State<AppState>, s: EntSession, Query(q): Query<Filtre>) -> Res {
    s.require_staff()?;
    let e = st
        .ent
        .exporter_responsables_pour_acteur(
            &s.role,
            s.etablissement_id,
            s.user_id,
            &q.export(),
            q.etiquettes,
        )
        .await
        .map_err(map_db)?;
    attachment_response_dyn(e.contenu, &e.nom, CSV)
}

async fn reversibilite(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res {
    s.require_staff()?;
    let octets = st
        .ent
        .exporter_reversibilite_eleve(&s.role, s.etablissement_id, s.user_id, id)
        .await
        .map_err(map_db)?;
    st.ent
        .exports_tracer_a(
            s.etablissement_id,
            s.user_id,
            "dossier",
            "dossier d'un élève",
            ent_db::echanges_securite::PersonnesExport::Liste(vec![("eleve", id)]),
        )
        .await
        .map_err(map_db)?;
    attachment_response_dyn(octets, &format!("eleve-{id}.json"), "application/json")
}
