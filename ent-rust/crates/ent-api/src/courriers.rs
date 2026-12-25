//! Courriers, convocations et listes (`ent-courriers`) : liste des documents, pré-remplissage, PDF, texte propre à
//! l'établissement, et impression des pièces disciplinaires déjà émises.
//!
//! L'établissement et l'acteur viennent de la session. Les droits sont vérifiés par `ent-db` pour chaque document.
//! Les réponses portent des noms et des adresses : jamais gardées en cache. **Aucune route sans session.**

use std::collections::BTreeMap;

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_courriers::{
    composer, contenu, contenu_fige, modele, Entete, Erreur, Forme, Modele, Reglage, Valeurs,
    MODELES,
};
use ent_db::courriers::CibleCourrier;
use ent_pdf::{rendre_document, Contenu, Meta};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

/// Bornes d'une saisie : un courrier, pas un fichier.
const VALEUR_MAX: usize = 4000;
const LIGNES_MAX: usize = 1500;

pub fn routes() -> Router<AppState> {
    Router::new()
        .merge(crate::courriers_serie::routes())
        .route("/courriers/modeles", get(lister))
        .route("/courriers/{code}/preparer", post(preparer))
        .route("/courriers/{code}/pdf", post(pdf))
        // Même document, rendu en base64 : le navigateur en fait un lien à enregistrer.
        .route("/courriers/{code}/apercu", post(apercu))
        .route("/courriers/{code}/reglage", get(lire_reglage).put(regler))
        .route(
            "/courriers/discipline/{procedure}/pieces/{piece}",
            get(piece_pdf),
        )
}

pub(crate) fn connu(code: &str) -> Res<&'static Modele> {
    modele(code).ok_or((StatusCode::NOT_FOUND, "document inconnu".into()))
}

pub(crate) fn sans_cache(corps: impl IntoResponse) -> Response {
    ([(header::CACHE_CONTROL, "no-store")], corps).into_response()
}

fn fichier(nom: &str, octets: Vec<u8>) -> Response {
    (
        [
            (header::CONTENT_TYPE, "application/pdf".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("inline; filename=\"{nom}.pdf\""),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        octets,
    )
        .into_response()
}

async fn lister(State(s): State<AppState>, se: EntSession) -> Res<Response> {
    let mut out: Vec<&Modele> = Vec::new();
    for m in MODELES.iter().flat_map(|g| g.iter()) {
        if s.ent
            .courrier_autorise(se.etablissement_id, se.user_id, &se.role, m)
            .await
            .map_err(map_db)?
        {
            out.push(m);
        }
    }
    Ok(sans_cache(Json(out)))
}

async fn preparer(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(cible): Json<CibleCourrier>,
) -> Res<Response> {
    let m = connu(&code)?;
    let p = s
        .ent
        .courrier_preparer_for_actor(se.etablissement_id, se.user_id, &se.role, m, &cible)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(Json(p)))
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct Demande {
    #[serde(default)]
    pub(crate) cible: CibleCourrier,
    /// Champs complétés ou corrigés à la main ; une valeur vide efface la valeur proposée.
    #[serde(default)]
    pub(crate) champs: BTreeMap<String, String>,
    /// Tableaux corrigés à la main (remplacent ceux proposés).
    #[serde(default)]
    pub(crate) tables: BTreeMap<String, Vec<Vec<String>>>,
    /// Adresse corrigée à la main (nom puis lignes).
    pub(crate) destinataire: Option<Vec<String>>,
}

pub(crate) fn borner(d: &Demande) -> Res<()> {
    let trop = d.champs.values().any(|v| v.chars().count() > VALEUR_MAX)
        || d.tables.values().any(|t| {
            t.len() > LIGNES_MAX
                || t.iter()
                    .any(|l| l.len() > 12 || l.iter().any(|c| c.chars().count() > 300))
        })
        || d.destinataire
            .as_ref()
            .is_some_and(|a| a.len() > 8 || a.iter().any(|l| l.chars().count() > 120));
    if trop {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "saisie trop longue".into(),
        ));
    }
    Ok(())
}

fn refus(e: Erreur) -> (StatusCode, String) {
    (StatusCode::UNPROCESSABLE_ENTITY, e.to_string())
}

async fn pdf(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(d): Json<Demande>,
) -> Res<Response> {
    let m = connu(&code)?;
    Ok(fichier(m.code, produire(&s, &se, m, d).await?))
}

#[derive(Serialize)]
struct Apercu {
    nom: String,
    pdf_base64: String,
}

async fn apercu(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(d): Json<Demande>,
) -> Res<Response> {
    use base64::Engine as _;
    let m = connu(&code)?;
    let octets = produire(&s, &se, m, d).await?;
    Ok(sans_cache(Json(Apercu {
        nom: format!("{}.pdf", m.code),
        pdf_base64: base64::engine::general_purpose::STANDARD.encode(octets),
    })))
}

async fn produire(s: &AppState, se: &EntSession, m: &'static Modele, d: Demande) -> Res<Vec<u8>> {
    let (contenu, etablissement) = composer_un(s, se, m, d).await?;
    let habillage = s
        .ent
        .habillage_documents(se.etablissement_id)
        .await
        .map_err(map_db)?;
    Ok(rendre_document(
        meta(m, etablissement),
        &habillage,
        &contenu,
    ))
}

pub(crate) fn meta(m: &Modele, etablissement: String) -> Meta {
    Meta {
        titre: m.titre.into(),
        auteur: etablissement,
        creation: None,
    }
}

/// Le texte d'un document tel qu'il sera imprimé, et le nom de l'établissement.
pub(crate) async fn composer_un(
    s: &AppState,
    se: &EntSession,
    m: &'static Modele,
    d: Demande,
) -> Res<(Contenu, String)> {
    borner(&d)?;
    let p = s
        .ent
        .courrier_preparer_for_actor(se.etablissement_id, se.user_id, &se.role, m, &d.cible)
        .await
        .map_err(map_db)?;
    let reglage = s
        .ent
        .courrier_reglage_for_actor(se.etablissement_id, se.user_id, &se.role, m)
        .await
        .map_err(map_db)?;
    let mut v = Valeurs {
        champs: p.champs,
        tables: p.tables,
    };
    for (k, val) in d.champs {
        if val.trim().is_empty() {
            v.champs.remove(&k);
        } else {
            v.champs.insert(k, val);
        }
    }
    v.tables.extend(d.tables);
    let compose = composer(m, &v, &reglage).map_err(refus)?;
    let entete = Entete {
        reference: None,
        lieu_date: Some(p.lieu_date),
        // Un document sans adresse (liste, attestation…) n'en reçoit pas.
        destinataire: if matches!(m.forme, Forme::Lettre | Forme::Convocation) {
            d.destinataire.unwrap_or(p.destinataire)
        } else {
            Vec::new()
        },
        signataire: None,
    };
    Ok((contenu(compose, entete), p.etablissement))
}

#[derive(Debug, Serialize, Deserialize)]
struct ReglageCorps {
    corps: Option<String>,
    ajout: Option<String>,
}

#[derive(Serialize)]
struct ReglageLu {
    #[serde(flatten)]
    reglage: ReglageCorps,
    texte_fourni: &'static str,
    mentions_obligatoires: &'static [&'static str],
}

async fn lire_reglage(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
) -> Res<Response> {
    let m = connu(&code)?;
    let r = s
        .ent
        .courrier_reglage_for_actor(se.etablissement_id, se.user_id, &se.role, m)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(Json(ReglageLu {
        reglage: ReglageCorps {
            corps: r.corps,
            ajout: r.ajout,
        },
        texte_fourni: m.corps,
        mentions_obligatoires: m.mentions_obligatoires,
    })))
}

async fn regler(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(c): Json<ReglageCorps>,
) -> Res<StatusCode> {
    let m = connu(&code)?;
    let r = Reglage {
        corps: c.corps,
        ajout: c.ajout,
    };
    s.ent
        .courrier_regler_for_actor(se.etablissement_id, se.user_id, &se.role, m, &r)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Imprime une pièce disciplinaire telle qu'elle a été émise. La lecture de la procédure porte le contrôle des droits.
async fn piece_pdf(
    State(s): State<AppState>,
    se: EntSession,
    Path((procedure, piece)): Path<(Uuid, Uuid)>,
) -> Res<Response> {
    let proc = s
        .ent
        .discipline_procedure_for_actor(se.etablissement_id, se.user_id, &se.role, procedure)
        .await
        .map_err(map_db)?;
    let x = proc
        .pieces
        .into_iter()
        .find(|x| x.id == piece)
        .ok_or((StatusCode::NOT_FOUND, "pièce introuvable".to_string()))?;
    let (titre, forme) = match x.nature.as_str() {
        "information_prealable" => ("Information préalable", Forme::Lettre),
        "convocation_conseil" => ("Convocation au conseil de discipline", Forme::Convocation),
        "notification_sanction" => ("Notification de sanction", Forme::Lettre),
        "mesure_conservatoire" => ("Mesure conservatoire", Forme::Lettre),
        "levee_mesure" => ("Levée de la mesure conservatoire", Forme::Lettre),
        "classement" => ("Fin de la procédure", Forme::Lettre),
        _ => ("Courrier de procédure disciplinaire", Forme::Lettre),
    };
    let habillage = s
        .ent
        .habillage_documents(se.etablissement_id)
        .await
        .map_err(map_db)?;
    let entete = Entete {
        reference: Some(proc.numero.clone()),
        lieu_date: Some(format!("Le {}", x.emise_le.format("%d/%m/%Y"))),
        destinataire: Vec::new(),
        signataire: None,
    };
    let octets = rendre_document(
        Meta {
            titre: titre.into(),
            auteur: habillage.etablissement.clone(),
            creation: None,
        },
        &habillage,
        &contenu_fige(titre, &x.contenu, forme, entete),
    );
    Ok(fichier("piece-disciplinaire", octets))
}
