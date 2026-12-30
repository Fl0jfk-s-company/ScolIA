//! Routes `/postbac/*` du socle 51, lots PBA2 (unités, CFA partenaires, sous-publics, périodisation, effectifs) et PBA4 (CPGE).
//!
//! Aucune règle ici : droits (`postbac.unites`, `postbac.cpge`, `cpge.colles`, D-017), contrôles de nature, de chevauchement, de
//! trinôme, de colloscope et de note sont dans `ent-db`. Les dates de contrôle sont des paramètres (le jour de Paris par défaut).

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::{DateTime, NaiveDate, Utc};
use ent_db::postbac_pba2::{NouveauCfa, NouvelleUnite};
use ent_db::postbac_pba4::{
    proposer_rotation, DeclarationInscription, NouvelleColle, NouvelleConvention, OffreColle,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/postbac/references", get(references))
        .route("/postbac/cfa", get(cfa_liste).post(cfa_declarer))
        .route("/postbac/unites", get(unites_liste).post(unite_creer))
        .route("/postbac/unites/{id}/cfa", post(unite_cfa))
        .route("/postbac/unites/{id}/fermer", post(unite_fermer))
        .route(
            "/postbac/unites/{id}/sous-publics",
            get(sous_publics).post(sous_public_rattacher),
        )
        .route("/postbac/sous-publics/{id}", delete(sous_public_retirer))
        .route(
            "/postbac/unites/{id}/periodisation",
            get(periodisation).post(periodisation_choisir),
        )
        .route("/postbac/unites/{id}/effectifs", get(effectifs))
        .route("/postbac/unites/{id}/etudiants", get(etudiants))
        .route(
            "/postbac/cpge/conventions",
            get(conventions).post(convention),
        )
        .route("/postbac/cpge/inscriptions", post(inscription))
        .route("/postbac/cpge/non-inscrits", get(non_inscrits))
        .route("/postbac/cpge/trinomes", get(trinomes).post(trinome))
        .route(
            "/postbac/cpge/colloscopes",
            get(colloscopes).post(colloscope_proposer),
        )
        .route(
            "/postbac/cpge/colloscopes/rotation",
            post(colloscope_rotation),
        )
        .route(
            "/postbac/cpge/colloscopes/{id}/publier",
            post(colloscope_publier),
        )
        .route(
            "/postbac/cpge/colloscopes/{id}/evaluations",
            get(colle_evaluations).post(colle_evaluation_lier),
        )
        .route("/postbac/cpge/mon-colloscope", get(mon_colloscope))
        .route("/postbac/cpge/colles", get(colles_du_jour))
        .route(
            "/postbac/cpge/colles/{id}/notes",
            get(colle_notes).post(colle_noter),
        )
        .route("/postbac/cpge/colles/{id}/membres", get(colle_membres))
        .route("/postbac/cpge/colles/{id}/report", post(colle_reporter))
        .route("/postbac/cpge/heures", get(heures))
        .route(
            "/postbac/cpge/credits",
            get(credits).post(credits_attribuer),
        )
}

fn jour_defaut(j: Option<NaiveDate>) -> NaiveDate {
    j.unwrap_or_else(domain_eleve::horloge::jour_paris)
}

#[derive(Serialize)]
struct ChoixDto {
    id: Uuid,
    libelle: String,
}

#[derive(Serialize)]
struct ReferencesDto {
    annee_courante_id: Option<Uuid>,
    annee_courante_libelle: Option<String>,
    groupes: Vec<ChoixDto>,
    matieres: Vec<ChoixDto>,
    agents: Vec<ChoixDto>,
}

fn choix(v: Vec<ent_db::postbac_ref::Choix>) -> Vec<ChoixDto> {
    v.into_iter()
        .map(|c| ChoixDto {
            id: c.id,
            libelle: c.libelle,
        })
        .collect()
}

async fn references(State(st): State<AppState>, s: EntSession) -> Res<Json<ReferencesDto>> {
    let r = st
        .ent
        .postbac_references(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(ReferencesDto {
        annee_courante_id: r.annee_courante_id,
        annee_courante_libelle: r.annee_courante_libelle,
        groupes: choix(r.groupes),
        matieres: choix(r.matieres),
        agents: choix(r.agents),
    }))
}

// ───────────── PBA2 ─────────────

#[derive(Serialize)]
struct CfaDto {
    id: Uuid,
    raison_sociale: String,
    siret: String,
    uai: Option<String>,
    contact_nom: Option<String>,
    contact_courriel: Option<String>,
    archive: bool,
}

#[derive(Deserialize)]
struct CfaBody {
    raison_sociale: String,
    siret: String,
    uai: Option<String>,
    contact_nom: Option<String>,
    contact_courriel: Option<String>,
}

async fn cfa_liste(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<CfaDto>>> {
    let v = st
        .ent
        .cfa_lister(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(
        v.into_iter()
            .map(|c| CfaDto {
                id: c.id,
                raison_sociale: c.raison_sociale,
                siret: c.siret,
                uai: c.uai,
                contact_nom: c.contact_nom,
                contact_courriel: c.contact_courriel,
                archive: c.archive,
            })
            .collect(),
    ))
}

async fn cfa_declarer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CfaBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .cfa_declarer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &NouveauCfa {
                raison_sociale: b.raison_sociale,
                siret: b.siret,
                uai: b.uai,
                contact_nom: b.contact_nom,
                contact_courriel: b.contact_courriel,
            },
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Serialize)]
struct UniteDto {
    id: Uuid,
    nature: String,
    code: String,
    libelle: String,
    formation_code: Option<String>,
    modele: Option<String>,
    cfa_partenaire_id: Option<Uuid>,
    convention_objet_id: Option<Uuid>,
    numero_declaration_activite: Option<String>,
    du: NaiveDate,
    au: Option<NaiveDate>,
}

#[derive(Deserialize)]
struct UniteBody {
    nature: String,
    code: String,
    libelle: String,
    formation_code: Option<String>,
    modele: Option<String>,
    cfa_partenaire_id: Option<Uuid>,
    numero_declaration_activite: Option<String>,
    du: NaiveDate,
}

async fn unites_liste(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<UniteDto>>> {
    let v = st
        .ent
        .unite_lister(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(map_db)?;
    Ok(Json(
        v.into_iter()
            .map(|u| UniteDto {
                id: u.id,
                nature: u.nature,
                code: u.code,
                libelle: u.libelle,
                formation_code: u.formation_code,
                modele: u.modele,
                cfa_partenaire_id: u.cfa_partenaire_id,
                convention_objet_id: u.convention_objet_id,
                numero_declaration_activite: u.numero_declaration_activite,
                du: u.du,
                au: u.au,
            })
            .collect(),
    ))
}

async fn unite_creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<UniteBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .unite_creer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &NouvelleUnite {
                nature: b.nature,
                code: b.code,
                libelle: b.libelle,
                formation_code: b.formation_code,
                modele: b.modele,
                cfa_partenaire_id: b.cfa_partenaire_id,
                numero_declaration_activite: b.numero_declaration_activite,
                du: b.du,
            },
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct CfaUniteBody {
    cfa_id: Uuid,
    convention_objet_id: Option<Uuid>,
}

async fn unite_cfa(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CfaUniteBody>,
) -> Res<StatusCode> {
    st.ent
        .unite_cfa_partenaire(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.cfa_id,
            b.convention_objet_id,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct FermerBody {
    au: NaiveDate,
}

async fn unite_fermer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<FermerBody>,
) -> Res<StatusCode> {
    st.ent
        .unite_fermer(s.etablissement_id, s.user_id, &s.role, id, b.au)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize)]
struct SousPublicDto {
    id: Uuid,
    unite_id: Uuid,
    groupe_id: Uuid,
    nature: String,
}

#[derive(Deserialize)]
struct RattacherBody {
    groupe_id: Uuid,
    nature: String,
}

async fn sous_publics(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<SousPublicDto>>> {
    let v = st
        .ent
        .postbac_sous_publics(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(Json(
        v.into_iter()
            .map(|p| SousPublicDto {
                id: p.id,
                unite_id: p.unite_id,
                groupe_id: p.groupe_id,
                nature: p.nature,
            })
            .collect(),
    ))
}

async fn sous_public_rattacher(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RattacherBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let r = st
        .ent
        .postbac_sous_public_rattacher(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.groupe_id,
            &b.nature,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

async fn sous_public_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .postbac_sous_public_retirer(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct AnneeQuery {
    annee_id: Uuid,
}

#[derive(Deserialize)]
struct PeriodisationBody {
    annee_id: Uuid,
    mode: String,
}

async fn periodisation(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<AnneeQuery>,
) -> Res<Json<Option<String>>> {
    Ok(Json(
        st.ent
            .postbac_periodisation(s.etablissement_id, s.user_id, &s.role, id, q.annee_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn periodisation_choisir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PeriodisationBody>,
) -> Res<StatusCode> {
    st.ent
        .postbac_periodisation_choisir(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.annee_id,
            &b.mode,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct JourQuery {
    jour: Option<NaiveDate>,
}

#[derive(Serialize)]
struct EffectifDto {
    statut: String,
    effectif: i64,
}

async fn effectifs(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<JourQuery>,
) -> Res<Json<Vec<EffectifDto>>> {
    let v = st
        .ent
        .postbac_effectifs(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            jour_defaut(q.jour),
        )
        .await
        .map_err(map_db)?;
    Ok(Json(
        v.into_iter()
            .map(|e| EffectifDto {
                statut: e.statut,
                effectif: e.effectif,
            })
            .collect(),
    ))
}

async fn etudiants(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<JourQuery>,
) -> Res<Json<Vec<ChoixDto>>> {
    let v = st
        .ent
        .postbac_etudiants_unite(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            jour_defaut(q.jour),
        )
        .await
        .map_err(map_db)?;
    Ok(Json(choix(v)))
}

// ───────────── PBA4 ─────────────

#[derive(Deserialize)]
struct ConventionBody {
    unite_id: Uuid,
    universite_libelle: String,
    universite_uai: Option<String>,
    du: NaiveDate,
    au: Option<NaiveDate>,
    objet_id: Option<Uuid>,
}

async fn convention(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ConventionBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .cpge_convention_enregistrer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &NouvelleConvention {
                unite_id: b.unite_id,
                universite_libelle: b.universite_libelle,
                universite_uai: b.universite_uai,
                du: b.du,
                au: b.au,
                objet_id: b.objet_id,
            },
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct UniteQuery {
    unite_id: Uuid,
}

#[derive(Serialize)]
struct ConventionDto {
    id: Uuid,
    universite_libelle: String,
    du: NaiveDate,
    au: Option<NaiveDate>,
}

async fn conventions(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<UniteQuery>,
) -> Res<Json<Vec<ConventionDto>>> {
    let v = st
        .ent
        .cpge_conventions(s.etablissement_id, s.user_id, &s.role, q.unite_id)
        .await
        .map_err(map_db)?;
    Ok(Json(
        v.into_iter()
            .map(|c| ConventionDto {
                id: c.id,
                universite_libelle: c.universite_libelle,
                du: c.du,
                au: c.au,
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
struct InscriptionBody {
    eleve_id: Uuid,
    annee_id: Uuid,
    convention_id: Uuid,
    inscrit_le: Option<NaiveDate>,
    numero_etudiant: Option<String>,
    attestation_cvec_objet_id: Option<Uuid>,
}

async fn inscription(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<InscriptionBody>,
) -> Res<Json<Uuid>> {
    let id = st
        .ent
        .cpge_inscription_declarer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &DeclarationInscription {
                eleve_id: b.eleve_id,
                annee_id: b.annee_id,
                convention_id: b.convention_id,
                inscrit_le: b.inscrit_le,
                numero_etudiant: b.numero_etudiant,
                attestation_cvec_objet_id: b.attestation_cvec_objet_id,
            },
        )
        .await
        .map_err(map_db)?;
    Ok(Json(id))
}

#[derive(Deserialize)]
struct NonInscritsQuery {
    unite_id: Uuid,
    annee_id: Uuid,
    jour: Option<NaiveDate>,
}

#[derive(Serialize)]
struct NonInscritDto {
    eleve_id: Uuid,
    declaree: bool,
}

async fn non_inscrits(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<NonInscritsQuery>,
) -> Res<Json<Vec<NonInscritDto>>> {
    let v = st
        .ent
        .cpge_non_inscrits(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.unite_id,
            q.annee_id,
            jour_defaut(q.jour),
        )
        .await
        .map_err(map_db)?;
    Ok(Json(
        v.into_iter()
            .map(|e| NonInscritDto {
                eleve_id: e.eleve_id,
                declaree: e.declaree,
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
struct TrinomeBody {
    unite_id: Uuid,
    annee_id: Uuid,
    numero: i16,
    membres: Vec<Uuid>,
    du: Option<NaiveDate>,
}

async fn trinome(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<TrinomeBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .cpge_trinome_creer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.unite_id,
            b.annee_id,
            b.numero,
            &b.membres,
            jour_defaut(b.du),
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct TrinomesQuery {
    unite_id: Uuid,
    annee_id: Uuid,
    jour: Option<NaiveDate>,
}

#[derive(Serialize)]
struct MembreDto {
    eleve_id: Uuid,
    libelle: String,
}

#[derive(Serialize)]
struct TrinomeDto {
    id: Uuid,
    numero: i16,
    membres: Vec<MembreDto>,
}

async fn trinomes(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<TrinomesQuery>,
) -> Res<Json<Vec<TrinomeDto>>> {
    let v = st
        .ent
        .cpge_trinomes(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.unite_id,
            q.annee_id,
            jour_defaut(q.jour),
        )
        .await
        .map_err(map_db)?;
    let mut out: Vec<TrinomeDto> = Vec::new();
    for m in v {
        match out.last_mut() {
            Some(t) if t.id == m.trinome_id => t.membres.push(MembreDto {
                eleve_id: m.eleve_id,
                libelle: m.libelle,
            }),
            _ => out.push(TrinomeDto {
                id: m.trinome_id,
                numero: m.numero,
                membres: vec![MembreDto {
                    eleve_id: m.eleve_id,
                    libelle: m.libelle,
                }],
            }),
        }
    }
    Ok(Json(out))
}

#[derive(Deserialize)]
struct ColleBody {
    trinome_id: Uuid,
    matiere_id: Uuid,
    colleur_agent_id: Uuid,
    creneau_debut: DateTime<Utc>,
    duree_minutes: i32,
    salle_id: Option<Uuid>,
}

impl From<ColleBody> for NouvelleColle {
    fn from(c: ColleBody) -> Self {
        NouvelleColle {
            trinome_id: c.trinome_id,
            matiere_id: c.matiere_id,
            colleur_agent_id: c.colleur_agent_id,
            creneau_debut: c.creneau_debut,
            duree_minutes: c.duree_minutes,
            salle_id: c.salle_id,
        }
    }
}

#[derive(Deserialize)]
struct ProposerBody {
    unite_id: Uuid,
    annee_id: Uuid,
    periode_du: NaiveDate,
    periode_au: NaiveDate,
    colles: Vec<ColleBody>,
}

async fn colloscope_proposer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ProposerBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let colles: Vec<NouvelleColle> = b.colles.into_iter().map(Into::into).collect();
    let id = st
        .ent
        .cpge_colloscope_proposer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.unite_id,
            b.annee_id,
            (b.periode_du, b.periode_au),
            "saisie",
            &colles,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
struct OffreBody {
    matiere_id: Uuid,
    colleur_agent_id: Uuid,
    creneau_debut: DateTime<Utc>,
    duree_minutes: i32,
    salle_id: Option<Uuid>,
}

#[derive(Deserialize)]
struct RotationBody {
    unite_id: Uuid,
    annee_id: Uuid,
    trinome_ids: Vec<Uuid>,
    offres: Vec<OffreBody>,
    semaines: usize,
}

/// Proposition par rotation hebdomadaire : jamais publiée automatiquement (PBA-135).
async fn colloscope_rotation(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<RotationBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    if b.semaines > 60 {
        return Err((StatusCode::BAD_REQUEST, "au plus 60 semaines".into()));
    }
    let offres: Vec<OffreColle> = b
        .offres
        .into_iter()
        .map(|o| OffreColle {
            matiere_id: o.matiere_id,
            colleur_agent_id: o.colleur_agent_id,
            creneau_debut: o.creneau_debut,
            duree_minutes: o.duree_minutes,
            salle_id: o.salle_id,
        })
        .collect();
    let Some(colles) = proposer_rotation(&b.trinome_ids, &offres, b.semaines) else {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "rotation impossible : il faut au moins un trinôme, une offre, et pas plus d'offres que de trinômes".into()));
    };
    let debut = colles
        .iter()
        .map(|c| c.creneau_debut)
        .min()
        .map(|d| d.date_naive())
        .unwrap_or_else(|| jour_defaut(None));
    let fin = colles
        .iter()
        .map(|c| c.creneau_debut)
        .max()
        .map(|d| d.date_naive())
        .unwrap_or(debut);
    let id = st
        .ent
        .cpge_colloscope_proposer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.unite_id,
            b.annee_id,
            (debut, fin),
            "algorithme",
            &colles,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn colloscope_publier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .cpge_colloscope_publier(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct UniteAnneeQuery {
    unite_id: Uuid,
    annee_id: Uuid,
}

#[derive(Serialize)]
struct ColloscopeDto {
    id: Uuid,
    unite_id: Uuid,
    annee_id: Uuid,
    version: i32,
    etat: String,
    origine: String,
}

async fn colloscopes(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<UniteAnneeQuery>,
) -> Res<Json<Vec<ColloscopeDto>>> {
    let v = st
        .ent
        .cpge_colloscopes(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.unite_id,
            q.annee_id,
        )
        .await
        .map_err(map_db)?;
    Ok(Json(
        v.into_iter()
            .map(|c| ColloscopeDto {
                id: c.id,
                unite_id: c.unite_id,
                annee_id: c.annee_id,
                version: c.version,
                etat: c.etat,
                origine: c.origine,
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
struct MonColloscopeQuery {
    depuis: Option<NaiveDate>,
}

#[derive(Serialize)]
struct MaColleDto {
    id: Uuid,
    trinome_numero: i16,
    matiere_libelle: Option<String>,
    colleur_libelle: Option<String>,
    creneau_debut: DateTime<Utc>,
    duree_minutes: i32,
    salle_libelle: Option<String>,
    etat: String,
    motif_report: Option<String>,
    absent: Option<bool>,
    note: Option<f64>,
    appreciation: Option<String>,
}

#[derive(Serialize)]
struct MonColloscopeDto {
    colles: Vec<MaColleDto>,
    camarades: Vec<String>,
    credits: Option<i16>,
}

/// Le colloscope publié de l'étudiant connecté (son compte est rattaché à l'élève) : ses colles à partir de `depuis` (14 jours
/// avant aujourd'hui par défaut), sa propre note, ses camarades de trinôme et ses crédits. Jamais les notes des autres.
async fn mon_colloscope(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<MonColloscopeQuery>,
) -> Res<Json<MonColloscopeDto>> {
    let aujourdhui = domain_eleve::horloge::jour_paris();
    let depuis = q.depuis.unwrap_or(aujourdhui - chrono::Duration::days(14));
    let m = st
        .ent
        .cpge_mon_colloscope(s.etablissement_id, s.user_id, depuis, aujourdhui)
        .await
        .map_err(map_db)?;
    Ok(Json(MonColloscopeDto {
        colles: m
            .colles
            .into_iter()
            .map(|c| MaColleDto {
                id: c.id,
                trinome_numero: c.trinome_numero,
                matiere_libelle: c.matiere_libelle,
                colleur_libelle: c.colleur_libelle,
                creneau_debut: c.creneau_debut,
                duree_minutes: c.duree_minutes,
                salle_libelle: c.salle_libelle,
                etat: c.etat,
                motif_report: c.motif_report,
                absent: c.absent,
                note: c.note,
                appreciation: c.appreciation,
            })
            .collect(),
        camarades: m.camarades,
        credits: m.credits,
    }))
}

#[derive(Serialize)]
struct ColleDto {
    id: Uuid,
    trinome_id: Uuid,
    matiere_id: Uuid,
    matiere_libelle: Option<String>,
    colleur_agent_id: Uuid,
    creneau_debut: DateTime<Utc>,
    duree_minutes: i32,
    salle_id: Option<Uuid>,
    etat: String,
}

async fn colles_du_jour(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<JourQuery>,
) -> Res<Json<Vec<ColleDto>>> {
    let v = st
        .ent
        .cpge_colles_du_jour(s.etablissement_id, s.user_id, &s.role, jour_defaut(q.jour))
        .await
        .map_err(map_db)?;
    Ok(Json(
        v.into_iter()
            .map(|c| ColleDto {
                id: c.id,
                trinome_id: c.trinome_id,
                matiere_id: c.matiere_id,
                matiere_libelle: c.matiere_libelle,
                colleur_agent_id: c.colleur_agent_id,
                creneau_debut: c.creneau_debut,
                duree_minutes: c.duree_minutes,
                salle_id: c.salle_id,
                etat: c.etat,
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
struct NoteBody {
    eleve_id: Uuid,
    note: Option<f64>,
    #[serde(default)]
    absent: bool,
    appreciation: Option<String>,
}

#[derive(Serialize)]
struct NoteDto {
    eleve_id: Uuid,
    version: i32,
    absent: bool,
    note: Option<f64>,
    appreciation: Option<String>,
}

async fn colle_noter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<NoteBody>,
) -> Res<Json<i32>> {
    let v = st
        .ent
        .cpge_colle_noter(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.eleve_id,
            b.note,
            b.absent,
            b.appreciation,
        )
        .await
        .map_err(map_db)?;
    Ok(Json(v))
}

async fn colle_notes(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<NoteDto>>> {
    let v = st
        .ent
        .cpge_colle_notes(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(Json(
        v.into_iter()
            .map(|n| NoteDto {
                eleve_id: n.eleve_id,
                version: n.version,
                absent: n.absent,
                note: n.note,
                appreciation: n.appreciation,
            })
            .collect(),
    ))
}

#[derive(Serialize)]
struct EvaluationLiableDto {
    id: Uuid,
    titre: String,
    date_eval: NaiveDate,
}

#[derive(Serialize)]
struct MatiereCollesDto {
    matiere_id: Uuid,
    matiere_libelle: String,
    evaluation_id: Option<Uuid>,
    liables: Vec<EvaluationLiableDto>,
}

async fn colle_evaluations(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<MatiereCollesDto>>> {
    let v = st
        .ent
        .cpge_colle_evaluations(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(Json(
        v.into_iter()
            .map(|m| MatiereCollesDto {
                matiere_id: m.matiere_id,
                matiere_libelle: m.matiere_libelle,
                evaluation_id: m.evaluation_id,
                liables: m
                    .liables
                    .into_iter()
                    .map(|e| EvaluationLiableDto {
                        id: e.id,
                        titre: e.titre,
                        date_eval: e.date_eval,
                    })
                    .collect(),
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
struct LierEvaluationBody {
    matiere_id: Uuid,
    evaluation_id: Option<Uuid>,
}

async fn colle_evaluation_lier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<LierEvaluationBody>,
) -> Res<StatusCode> {
    st.ent
        .cpge_colle_evaluation_lier(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.matiere_id,
            b.evaluation_id,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn colle_membres(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ChoixDto>>> {
    Ok(Json(choix(
        st.ent
            .cpge_colle_membres(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    )))
}

#[derive(Deserialize)]
struct ReportBody {
    motif: String,
    nouveau_creneau: Option<DateTime<Utc>>,
    colleur_agent_id: Option<Uuid>,
}

async fn colle_reporter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReportBody>,
) -> Res<Json<Option<Uuid>>> {
    let remplacement = match (b.nouveau_creneau, b.colleur_agent_id) {
        (Some(d), Some(c)) => Some((d, c)),
        (None, None) => None,
        _ => {
            return Err((
                StatusCode::BAD_REQUEST,
                "un remplacement demande un créneau et un colleur".into(),
            ))
        }
    };
    let nouvelle = st
        .ent
        .cpge_colle_reporter(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b.motif,
            remplacement,
        )
        .await
        .map_err(map_db)?;
    Ok(Json(nouvelle))
}

#[derive(Deserialize)]
struct MoisQuery {
    mois: Option<NaiveDate>,
}

#[derive(Serialize)]
struct HeuresDto {
    colleur_agent_id: Uuid,
    minutes: i64,
    colles: i64,
}

async fn heures(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<MoisQuery>,
) -> Res<Json<Vec<HeuresDto>>> {
    let v = st
        .ent
        .cpge_heures_mois(s.etablissement_id, s.user_id, &s.role, jour_defaut(q.mois))
        .await
        .map_err(map_db)?;
    Ok(Json(
        v.into_iter()
            .map(|h| HeuresDto {
                colleur_agent_id: h.colleur_agent_id,
                minutes: h.minutes,
                colles: h.colles,
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
struct CreditQuery {
    eleve_id: Uuid,
    annee_id: Uuid,
}

async fn credits(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<CreditQuery>,
) -> Res<Json<Option<i16>>> {
    Ok(Json(
        st.ent
            .cpge_credits(
                s.etablissement_id,
                s.user_id,
                &s.role,
                q.eleve_id,
                q.annee_id,
            )
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Deserialize)]
struct CreditBody {
    eleve_id: Uuid,
    annee_id: Uuid,
    credits: i16,
    instance: String,
}

async fn credits_attribuer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreditBody>,
) -> Res<(StatusCode, Json<i32>)> {
    let v = st
        .ent
        .cpge_credits_attribuer(
            s.etablissement_id,
            s.user_id,
            &s.role,
            b.eleve_id,
            b.annee_id,
            b.credits,
            &b.instance,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}
