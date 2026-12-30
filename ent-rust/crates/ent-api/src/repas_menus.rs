//! Routes du socle 40, lot R5 « menus » : catalogue des plats et de leurs allergènes, menus composés et
//! publiés par la cuisine. L'établissement et l'acteur viennent de la session ; `ent-db` vérifie le droit
//! `repas.gerer`. **Aucune route sans session.** La lecture des familles reste `GET /menus-cantine` : la
//! publication d'un menu du midi y est reportée.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::NaiveDate;
use domain_eleve::{
    Allergene, CategoriePlat, LabelPlat, MotifModificationMenu, OptionMenu, PresenceAllergene,
};
use ent_db::{JourSemaine, LigneMenuSaisie, PlatSaisi, PlatVue, PublicationMenu, VersionMenuVue};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/repas/plats", get(plats).post(creer_plat))
        .route("/repas/plats/{id}", put(modifier_plat))
        .route("/repas/plats/{id}/allergenes", put(poser_allergenes))
        .route("/repas/plats/{id}/labels", put(poser_labels))
        .route("/repas/menus", get(semaine).put(poser_brouillon))
        .route("/repas/menus/{id}/publication", post(publier))
        .route("/repas/menus/{id}/versions", get(versions))
}

fn invalide(message: &str) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, message.to_string())
}

#[derive(Debug, Deserialize)]
struct PlatsQuery {
    #[serde(default)]
    actifs: bool,
}

async fn plats(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<PlatsQuery>,
) -> Res<Json<Vec<PlatVue>>> {
    Ok(Json(
        s.ent
            .plats_lister_for_actor(se.etablissement_id, &se.role, q.actifs)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct PlatBody {
    libelle: String,
    categorie: String,
    #[serde(default)]
    vegetarien: bool,
    #[serde(default)]
    origine_viande: Option<String>,
    #[serde(default)]
    de_saison: bool,
    #[serde(default = "actif_par_defaut")]
    actif: bool,
}

fn actif_par_defaut() -> bool {
    true
}

fn saisi(b: PlatBody) -> Res<(PlatSaisi, bool)> {
    let categorie =
        CategoriePlat::parse(&b.categorie).ok_or_else(|| invalide("catégorie inconnue"))?;
    Ok((
        PlatSaisi {
            libelle: b.libelle,
            categorie,
            vegetarien: b.vegetarien,
            origine_viande: b.origine_viande,
            de_saison: b.de_saison,
        },
        b.actif,
    ))
}

async fn creer_plat(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<PlatBody>,
) -> Res<Json<Uuid>> {
    let (plat, _) = saisi(b)?;
    Ok(Json(
        s.ent
            .plat_creer_for_actor(se.etablissement_id, &se.role, plat)
            .await
            .map_err(map_db)?,
    ))
}

async fn modifier_plat(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PlatBody>,
) -> Res<StatusCode> {
    let (plat, actif) = saisi(b)?;
    s.ent
        .plat_modifier_for_actor(se.etablissement_id, &se.role, id, plat, actif)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct AllergenesBody {
    /// `(code, présence)` : tout ou partie des 14 allergènes.
    presences: Vec<(String, String)>,
}

async fn poser_allergenes(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AllergenesBody>,
) -> Res<StatusCode> {
    let presences = b
        .presences
        .iter()
        .map(|(a, p)| Some((Allergene::parse(a)?, PresenceAllergene::parse(p)?)))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| invalide("allergène ou présence inconnus"))?;
    s.ent
        .plat_allergenes_poser_for_actor(se.etablissement_id, &se.role, id, &presences)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct LabelsBody {
    labels: Vec<String>,
}

async fn poser_labels(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<LabelsBody>,
) -> Res<StatusCode> {
    let labels = b
        .labels
        .iter()
        .map(|l| LabelPlat::parse(l))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| invalide("label inconnu"))?;
    s.ent
        .plat_labels_poser_for_actor(se.etablissement_id, &se.role, id, &labels)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct SemaineQuery {
    activite_id: Uuid,
    lundi: NaiveDate,
}

async fn semaine(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<SemaineQuery>,
) -> Res<Json<Vec<JourSemaine>>> {
    Ok(Json(
        s.ent
            .menus_semaine_for_actor(se.etablissement_id, &se.role, q.activite_id, q.lundi)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct LigneBody {
    #[serde(default)]
    option: Option<String>,
    plat_id: Uuid,
}

#[derive(Debug, Deserialize)]
struct BrouillonBody {
    activite_id: Uuid,
    jour: NaiveDate,
    lignes: Vec<LigneBody>,
}

async fn poser_brouillon(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<BrouillonBody>,
) -> Res<Json<Uuid>> {
    let lignes = b
        .lignes
        .into_iter()
        .map(|l| {
            let option = match l.option.as_deref() {
                None | Some("") => None,
                Some(o) => Some(OptionMenu::parse(o)?),
            };
            Some(LigneMenuSaisie {
                option,
                plat_id: l.plat_id,
            })
        })
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| invalide("option de menu inconnue"))?;
    let (menu_id, _) = s
        .ent
        .menu_brouillon_poser_for_actor(
            se.etablissement_id,
            &se.role,
            b.activite_id,
            b.jour,
            &lignes,
        )
        .await
        .map_err(map_db)?;
    Ok(Json(menu_id))
}

#[derive(Debug, Deserialize)]
struct PublierBody {
    #[serde(default)]
    motif: Option<String>,
}

async fn publier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PublierBody>,
) -> Res<Json<PublicationMenu>> {
    let motif = match b.motif.as_deref() {
        None | Some("") => None,
        Some(m) => Some(MotifModificationMenu::parse(m).ok_or_else(|| invalide("motif inconnu"))?),
    };
    let resultat = s
        .ent
        .menu_publier_for_actor(se.etablissement_id, &se.role, se.user_id, id, motif)
        .await
        .map_err(map_db)?;
    if matches!(resultat, PublicationMenu::Publie { .. }) {
        s.ent
            .menu_reporter_au_menu_du_jour(se.etablissement_id, &se.role, se.user_id, id)
            .await
            .map_err(map_db)?;
    }
    Ok(Json(resultat))
}

async fn versions(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<VersionMenuVue>>> {
    Ok(Json(
        s.ent
            .menu_versions_lister_for_actor(se.etablissement_id, &se.role, id)
            .await
            .map_err(map_db)?,
    ))
}
