//! Routes `/pilotage/*` du socle 47 (lots PI1 à PI4) : catalogue, périodes, valeurs, comparaison N-1, tableau de bord.
//!
//! Aucune règle ici : droits (`pilotage.lire`, `pilotage.parametrer`), seuils k, masquage secondaire, axes permis et cloisonnement par
//! établissement sont dans `ent-db`. **Toute valeur sort par `pilotage_valeur`** (R-PI4) : une cellule masquée n'a ni numérateur, ni
//! dénominateur, ni effectif, ni taux dans la réponse. Types JSON : `ent_types::pilotage`.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use domain_eleve::pilotage::Diffusion;
use ent_db::pilotage_pi3::ValeurDiffusee;
use ent_types::pilotage::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/pilotage/indicateurs", get(catalogue))
        .route("/pilotage/indicateurs/{code}", put(parametrer))
        .route("/pilotage/parametrage", get(parametrage))
        .route(
            "/pilotage/periodes",
            get(lire_periodes).post(ouvrir_periode),
        )
        .route("/pilotage/calculs", post(recalculer))
        .route("/pilotage/valeurs", get(valeurs))
        .route("/pilotage/comparaison", get(comparaison))
        .route("/pilotage/tableau", get(tableau))
        .route(
            "/pilotage/modeles/{profil}",
            get(lire_modele)
                .put(definir_modele)
                .delete(reinitialiser_modele),
        )
        .route("/pilotage/epingles", post(epingler))
        .route("/pilotage/commentaires", get(commentaires).post(commenter))
        .route("/pilotage/commentaires/{id}", axum::routing::delete(retirer_commentaire))
        .route("/pilotage/export", get(exporter))
        .route("/pilotage/exports", get(exports))
        .route(
            "/pilotage/epingles/{code}",
            axum::routing::delete(desepingler),
        )
}

fn texte_diffusion(d: Diffusion) -> &'static str {
    match d {
        Diffusion::Publiable => "publiable",
        Diffusion::MasquePrimaire => "masque_primaire",
        Diffusion::MasqueSecondaire => "masque_secondaire",
        Diffusion::SansObjet => "sans_objet",
        Diffusion::Incomplet => "incomplet",
    }
}

/// Convertit les valeurs de la porte unique ; la porte ne rend déjà aucun nombre pour une cellule masquée, ce qu'on conserve tel quel.
fn en_dto(v: ValeurDiffusee, libelles: &HashMap<Uuid, String>) -> ValeurDto {
    ValeurDto {
        modalite_id: v.modalite_1,
        modalite_libelle: v.modalite_1.and_then(|m| libelles.get(&m).cloned()),
        diffusion: texte_diffusion(v.diffusion).to_string(),
        numerateur: v.numerateur,
        denominateur: v.denominateur,
        effectif_base: v.effectif_base,
        taux: v.taux.map(|t| t.texte()),
        fiabilite_pct: v.fiabilite_pct,
        calcule_le: v.calcule_le,
    }
}

async fn libelles(
    st: &AppState,
    s: &EntSession,
    lots: &[&[ValeurDiffusee]],
) -> Res<HashMap<Uuid, String>> {
    let mut ids: Vec<Uuid> = lots
        .iter()
        .flat_map(|l| l.iter())
        .filter_map(|v| v.modalite_1)
        .collect();
    ids.sort();
    ids.dedup();
    let l = st
        .ent
        .pilotage_modalites_libelles(s.etablissement_id, s.user_id, &s.role, &ids)
        .await
        .map_err(map_db)?;
    Ok(l.into_iter().collect())
}

async fn catalogue(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<IndicateurDto>>> {
    let l = st
        .ent
        .pilotage_catalogue(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(
        l.into_iter()
            .map(|i| IndicateurDto {
                code: i.code,
                domaine: i.domaine,
                libelle: i.libelle,
                sensibilite: i.sensibilite,
                unite: i.unite,
                periode_min: i.periode_min,
                k: i.k,
                complement: i.complement,
                axes: i.axes,
            })
            .collect(),
    ))
}

async fn parametrer(
    State(st): State<AppState>,
    s: EntSession,
    Path(code): Path<String>,
    Json(b): Json<ParametrerIndicateurBody>,
) -> Res<StatusCode> {
    st.ent
        .pilotage_parametrer(s.etablissement_id, s.user_id, &s.role, &code, b.masque, b.k)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct FiltrePeriodes {
    nature: Option<String>,
}

/// Les périodes existantes (droit `pilotage.lire`) : aucune n'est créée ici.
async fn lire_periodes(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltrePeriodes>,
) -> Res<Json<Vec<PeriodeLueDto>>> {
    let l = st
        .ent
        .pilotage_periodes_lire(s.etablissement_id, s.user_id, &s.role, f.nature.as_deref())
        .await
        .map_err(map_db)?;
    Ok(Json(
        l.into_iter()
            .map(|p| PeriodeLueDto {
                id: p.id,
                annee_id: p.annee_id,
                nature: p.nature,
                debut: p.debut,
                fin: p.fin,
            })
            .collect(),
    ))
}

async fn ouvrir_periode(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<OuvrirPeriodeBody>,
) -> Res<(StatusCode, Json<PeriodeDto>)> {
    let id = st
        .ent
        .pilotage_periode_assurer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.annee_id,
            &b.nature,
            b.debut,
            b.fin,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(PeriodeDto { id })))
}

async fn recalculer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<RecalculerBody>,
) -> Res<Json<CalculDto>> {
    let calcul_id = st
        .ent
        .pilotage_recalculer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &b.code,
            b.periode_id,
        )
        .await
        .map_err(map_db)?;
    Ok(Json(CalculDto { calcul_id }))
}

#[derive(Debug, Deserialize)]
struct FiltreValeurs {
    code: String,
    periode_id: Uuid,
}

async fn valeurs(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreValeurs>,
) -> Res<Json<ValeursDto>> {
    let v = st
        .ent
        .pilotage_valeur(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &f.code,
            f.periode_id,
        )
        .await
        .map_err(map_db)?;
    let l = libelles(&st, &s, &[&v]).await?;
    Ok(Json(ValeursDto {
        code: f.code,
        periode_id: f.periode_id,
        valeurs: v.into_iter().map(|x| en_dto(x, &l)).collect(),
    }))
}

async fn comparaison(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreValeurs>,
) -> Res<Json<ComparaisonDto>> {
    let c = st
        .ent
        .pilotage_comparaison_n1(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &f.code,
            f.periode_id,
        )
        .await
        .map_err(map_db)?;
    let l = libelles(&st, &s, &[&c.actuelle, &c.precedente]).await?;
    Ok(Json(ComparaisonDto {
        code: f.code,
        periode_id: f.periode_id,
        actuelle: c.actuelle.into_iter().map(|x| en_dto(x, &l)).collect(),
        periode_precedente_id: c.periode_precedente,
        precedente: c.precedente.into_iter().map(|x| en_dto(x, &l)).collect(),
    }))
}

#[derive(Debug, Deserialize)]
struct FiltreTableau {
    profil: String,
    periode_id: Uuid,
}

async fn tableau(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreTableau>,
) -> Res<Json<TableauDto>> {
    let t = st
        .ent
        .pilotage_tableau(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &f.profil,
            f.periode_id,
        )
        .await
        .map_err(map_db)?;
    let tout: Vec<&[ValeurDiffusee]> = t
        .tuiles
        .iter()
        .filter_map(|x| x.valeurs.as_deref())
        .collect();
    let l = libelles(&st, &s, &tout).await?;
    Ok(Json(TableauDto {
        profil: t.profil,
        modele_etablissement: t.modele_etablissement,
        periode_id: f.periode_id,
        tuiles: t
            .tuiles
            .into_iter()
            .map(|x| TuileDto {
                code: x.code,
                libelle: x.libelle,
                largeur: x.largeur,
                epinglee: x.epinglee,
                valeurs: x
                    .valeurs
                    .map(|v| v.into_iter().map(|y| en_dto(y, &l)).collect()),
            })
            .collect(),
    }))
}

async fn parametrage(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ReglageIndicateurDto>>> {
    let l = st
        .ent
        .pilotage_parametrage(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(
        l.into_iter()
            .map(|i| ReglageIndicateurDto {
                code: i.code,
                domaine: i.domaine,
                libelle: i.libelle,
                k_defaut: i.k_defaut,
                k: i.k,
                masque: i.masque,
            })
            .collect(),
    ))
}

async fn lire_modele(
    State(st): State<AppState>,
    s: EntSession,
    Path(profil): Path<String>,
) -> Res<Json<ModeleDto>> {
    let (tuiles, modele_etablissement) = st
        .ent
        .pilotage_modele_composition(s.etablissement_id, s.user_id, &s.role, &profil)
        .await
        .map_err(map_db)?;
    Ok(Json(ModeleDto {
        profil,
        modele_etablissement,
        tuiles: tuiles
            .into_iter()
            .map(|(code, largeur)| TuileModeleBody { code, largeur })
            .collect(),
    }))
}

async fn definir_modele(
    State(st): State<AppState>,
    s: EntSession,
    Path(profil): Path<String>,
    Json(b): Json<DefinirModeleBody>,
) -> Res<StatusCode> {
    let tuiles: Vec<(String, i16)> = b.tuiles.into_iter().map(|t| (t.code, t.largeur)).collect();
    st.ent
        .pilotage_modele_definir(s.etablissement_id, s.user_id, &s.role, &profil, &tuiles)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn reinitialiser_modele(
    State(st): State<AppState>,
    s: EntSession,
    Path(profil): Path<String>,
) -> Res<StatusCode> {
    st.ent
        .pilotage_modele_reinitialiser(s.etablissement_id, s.user_id, &s.role, &profil)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn epingler(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<EpingleBody>,
) -> Res<StatusCode> {
    st.ent
        .pilotage_epingler(s.etablissement_id, s.user_id, &s.role, &b.code)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn desepingler(
    State(st): State<AppState>,
    s: EntSession,
    Path(code): Path<String>,
) -> Res<StatusCode> {
    st.ent
        .pilotage_desepingler(s.etablissement_id, s.user_id, &s.role, &code)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

fn date_heure_fr(d: chrono::DateTime<chrono::Utc>) -> String {
    (d + chrono::Duration::hours(domain_eleve::horloge::decalage_paris_heures(d).into())).format("%d/%m/%Y %H:%M").to_string()
}

#[derive(Debug, Deserialize)]
struct FiltrePeriode {
    periode_id: Uuid,
}

async fn commentaires(State(st): State<AppState>, s: EntSession, Query(f): Query<FiltrePeriode>) -> Res<Json<Vec<CommentaireDto>>> {
    let l = st.ent.pilotage_commentaires(s.etablissement_id, s.user_id, &s.role, f.periode_id).await.map_err(map_db)?;
    Ok(Json(
        l.into_iter()
            .map(|c| CommentaireDto { id: c.id, indicateur_code: c.indicateur_code, texte: c.texte, auteur: c.auteur, date: date_heure_fr(c.cree_le) })
            .collect(),
    ))
}

async fn commenter(State(st): State<AppState>, s: EntSession, Json(b): Json<CommenterBody>) -> Res<StatusCode> {
    st.ent
        .pilotage_commenter(s.etablissement_id, s.user_id, &s.role, b.periode_id, b.indicateur_code.as_deref(), &b.texte)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn retirer_commentaire(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent.pilotage_commentaire_retirer(s.etablissement_id, s.user_id, &s.role, id).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn exporter(State(st): State<AppState>, s: EntSession, Query(f): Query<FiltreValeurs>) -> Res<impl axum::response::IntoResponse> {
    let csv = st.ent.pilotage_exporter(s.etablissement_id, s.user_id, &s.role, &f.code, f.periode_id).await.map_err(map_db)?;
    Ok((
        [
            (axum::http::header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (axum::http::header::CONTENT_DISPOSITION, "attachment; filename=\"pilotage.csv\"".to_string()),
        ],
        format!("\u{feff}{csv}"),
    ))
}

async fn exports(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ExportTraceDto>>> {
    let l = st.ent.pilotage_exports(s.etablissement_id, s.user_id, &s.role).await.map_err(map_db)?;
    Ok(Json(
        l.into_iter()
            .map(|e| ExportTraceDto {
                indicateur_code: e.indicateur_code,
                periode: format!("{} au {}", e.debut.format("%d/%m/%Y"), e.fin.format("%d/%m/%Y")),
                auteur: e.auteur,
                date: date_heure_fr(e.cree_le),
            })
            .collect(),
    ))
}
