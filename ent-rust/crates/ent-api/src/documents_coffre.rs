//! Routes du socle 7, lots D4 et D12 : le coffre de documents (famille, élève majeur, agent), l'ouverture d'un document
//! du coffre, l'export, les accusés d'ouverture et les mises à disposition.
//!
//! L'établissement et l'acteur viennent de la session, jamais du corps. Aucune règle ici : `ent-db` relit à chaque appel
//! le lien avec autorité parentale, la sensibilité et l'état du document (un document qui n'est pas le sien, retiré,
//! annulé ou que le droit du jour n'ouvre plus répond « introuvable », sans indice). Les réponses portent des titres de
//! documents d'élèves : jamais gardées en cache ; les fichiers sont servis en pièce jointe, sans interprétation par le
//! navigateur. **Aucune route sans session.**

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine as _;
use chrono::{DateTime, Utc};
use ent_db::documents_coffre::{DestinataireMad, FiltreCoffre};
use ent_db::documents_repo::FiltreRegistre;
use ent_db::Acteur;
use ent_types::documents_coffre::{
    AccuseDto, DestinataireDto, DestinatairePossibleDto, FiltreCoffreDto, FiltreRegistreDto,
    LigneCoffreDto, LigneRegistreDto, MettreADispositionDto, MiseADispositionDto, MotifDto,
    NonOuvertDto, RetraitDto,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/documents/coffre", get(lister))
        .route("/documents/coffre/export", get(exporter))
        .route("/documents/coffre/{id}/fichier", get(ouvrir))
        .route("/documents/non-ouverts", get(non_ouverts))
        .route("/documents/registre", get(registre))
        .route(
            "/documents/certificats-scolarite/{eleve_id}",
            post(certificat_scolarite),
        )
        .route(
            "/documents/certificats-radiation/{eleve_id}",
            post(certificat_radiation),
        )
        .route("/documents/{id}/accuses", get(accuses))
        .route("/documents/{id}/destinataires", get(destinataires))
        .route(
            "/documents/{id}/mises-a-disposition",
            post(mettre_a_disposition),
        )
        .route("/documents/mises-a-disposition/{id}/retrait", post(retirer))
        .route("/documents/mises-a-disposition/{id}/rendre", post(rendre))
}

fn acteur(se: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    }
}

/// Le geste au comptoir : émettre le certificat de scolarité du jour (numéro, code de vérification, cachet, dépôt
/// dans l'espace des titulaires) et le rendre pour impression. Les droits et la scolarisation sont vérifiés par
/// `ent-db`.
async fn certificat_scolarite(
    State(s): State<AppState>,
    se: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Response> {
    let a = acteur(&se);
    let moteur = crate::moteur_documents::MoteurDocuments::depuis_env();
    let emis = s
        .ent
        .emettre_certificat_scolarite_for_actor(&a, eleve_id, &moteur.moteur())
        .await
        .map_err(map_db)?;
    let lu = s
        .ent
        .lire_document_for_actor(&a, emis.document_id, None)
        .await
        .map_err(map_db)?;
    let depose = s
        .ent
        .document_dans_un_espace(se.etablissement_id, emis.document_id)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(serde_json::json!({
        "depose": depose,
        "nom": format!("certificat-scolarite-{}.pdf", emis.numero_affiche.replace('/', "-")),
        "pdf_base64": base64::engine::general_purpose::STANDARD.encode(&lu.octets),
    })))
}

/// Certificat de radiation d'un élève parti.
async fn certificat_radiation(
    State(s): State<AppState>,
    se: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Response> {
    let a = acteur(&se);
    let moteur = crate::moteur_documents::MoteurDocuments::depuis_env();
    let emis = s
        .ent
        .emettre_certificat_radiation_for_actor(&a, eleve_id, &moteur.moteur())
        .await
        .map_err(map_db)?;
    let lu = s
        .ent
        .lire_document_for_actor(&a, emis.document_id, None)
        .await
        .map_err(map_db)?;
    let depose = s
        .ent
        .document_dans_un_espace(se.etablissement_id, emis.document_id)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(serde_json::json!({
        "depose": depose,
        "nom": format!("certificat-radiation-{}.pdf", emis.numero_affiche.replace('/', "-")),
        "pdf_base64": base64::engine::general_purpose::STANDARD.encode(&lu.octets),
    })))
}

fn filtre(f: FiltreCoffreDto) -> FiltreCoffre {
    FiltreCoffre {
        eleve_id: f.eleve_id,
        pour_moi: f.pour_moi,
        annee: f.annee,
        famille: f.famille.filter(|s| !s.trim().is_empty()),
    }
}

fn sans_cache<T: serde::Serialize>(j: T) -> Response {
    let mut r = axum::response::IntoResponse::into_response(Json(j));
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// Fichier servi en pièce jointe : jamais gardé en cache, jamais interprété par le navigateur.
fn fichier(octets: Vec<u8>, nom: &str, type_mime: &'static str) -> Res<Response> {
    let sur: String = nom
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let mut r = Response::new(Body::from(octets));
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(type_mime));
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!("attachment; filename=\"{sur}\"")).map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "nom de fichier".to_string(),
            )
        })?,
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    Ok(r)
}

async fn lister(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FiltreCoffreDto>,
) -> Res<Response> {
    let l = s
        .ent
        .coffre_for_actor(&acteur(&se), &filtre(f))
        .await
        .map_err(map_db)?;
    Ok(sans_cache(
        l.into_iter()
            .map(|x| LigneCoffreDto {
                mise_a_disposition_id: x.mise_a_disposition_id,
                document_id: x.document_id,
                nature_code: x.nature_code,
                titre: x.titre,
                numero_affiche: x.numero_affiche,
                eleve_id: x.eleve_id,
                sensibilite: x.sensibilite,
                depuis: x.depuis,
                premiere_ouverture_le: x.premiere_ouverture_le,
                numero_version: x.numero_version,
            })
            .collect::<Vec<_>>(),
    ))
}

async fn ouvrir(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Response> {
    let d = s
        .ent
        .ouvrir_du_coffre_for_actor(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    fichier(
        d.octets,
        &format!("document-{}.pdf", d.document_id),
        "application/pdf",
    )
}

async fn exporter(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FiltreCoffreDto>,
) -> Res<Response> {
    let e = s
        .ent
        .exporter_coffre_for_actor(&acteur(&se), &filtre(f))
        .await
        .map_err(map_db)?;
    let mut r = fichier(e.octets, &e.nom_fichier, "application/zip")?;
    if let Ok(v) = HeaderValue::from_str(&e.nb_documents.to_string()) {
        r.headers_mut().insert("x-ent-nb-documents", v);
    }
    Ok(r)
}

async fn registre(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FiltreRegistreDto>,
) -> Res<Response> {
    let l = s
        .ent
        .registre_for_actor(
            &acteur(&se),
            FiltreRegistre {
                nature_code: f.nature_code.filter(|n| !n.trim().is_empty()),
                eleve_id: f.eleve_id,
                etat: f.etat.filter(|n| !n.trim().is_empty()),
                limite: f.limite,
            },
        )
        .await
        .map_err(map_db)?;
    Ok(sans_cache(
        l.into_iter()
            .map(|x| LigneRegistreDto {
                document_id: x.document_id,
                nature_code: x.nature_code,
                numero_affiche: x.numero_affiche,
                etat: x.etat,
                titre: x.titre,
                titre_neutre_servi: x.titre_neutre_servi,
                sensibilite: x.sensibilite,
                eleve_id: x.eleve_id,
                version_courante: x.version_courante,
                cree_le: x.cree_le,
            })
            .collect::<Vec<_>>(),
    ))
}

async fn destinataires(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Response> {
    let l = s
        .ent
        .destinataires_possibles_for_actor(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(
        l.into_iter()
            .map(|d| DestinatairePossibleDto {
                destinataire: match d.genre {
                    "eleve" => DestinataireDto::Eleve(d.id),
                    "agent" => DestinataireDto::Agent(d.id),
                    _ => DestinataireDto::Personne(d.id),
                },
                libelle: d.libelle,
                au_coffre: d.au_coffre,
            })
            .collect::<Vec<_>>(),
    ))
}

async fn accuses(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Response> {
    let l = s
        .ent
        .accuses_for_actor(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(
        l.into_iter()
            .map(|a| AccuseDto {
                mise_a_disposition_id: a.mise_a_disposition_id,
                titulaire: a.titulaire.to_string(),
                destinataire: a.destinataire,
                canal: a.canal,
                depuis: a.depuis,
                premiere_ouverture_le: a.premiere_ouverture_le,
                retiree_le: a.retiree_le,
                retrait_motif: a.retrait_motif,
                accuse_demande: a.accuse_demande,
            })
            .collect::<Vec<_>>(),
    ))
}

#[derive(Deserialize)]
struct FiltreNonOuverts {
    famille: String,
    /// Les mises à disposition faites avant cet instant (RFC 3339) ; par défaut, maintenant.
    #[serde(default)]
    avant: Option<DateTime<Utc>>,
}

async fn non_ouverts(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FiltreNonOuverts>,
) -> Res<Response> {
    let l = s
        .ent
        .non_ouverts_for_actor(&acteur(&se), &f.famille, f.avant.unwrap_or_else(Utc::now))
        .await
        .map_err(map_db)?;
    Ok(sans_cache(
        l.into_iter()
            .map(|n| NonOuvertDto {
                document_id: n.document_id,
                mise_a_disposition_id: n.mise_a_disposition_id,
                nature_code: n.nature_code,
                depuis: n.depuis,
            })
            .collect::<Vec<_>>(),
    ))
}

async fn mettre_a_disposition(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MettreADispositionDto>,
) -> Res<(StatusCode, Json<MiseADispositionDto>)> {
    let dest = match b.destinataire {
        DestinataireDto::Personne(p) => DestinataireMad::Personne(p),
        DestinataireDto::Eleve(e) => DestinataireMad::Eleve(e),
        DestinataireDto::Agent(a) => DestinataireMad::Agent(a),
    };
    let mad = s
        .ent
        .mettre_a_disposition_for_actor(&acteur(&se), id, dest)
        .await
        .map_err(map_db)?;
    Ok((
        StatusCode::CREATED,
        Json(MiseADispositionDto {
            mise_a_disposition_id: mad,
        }),
    ))
}

async fn retirer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifDto>,
) -> Res<Response> {
    let ouvert = s
        .ent
        .retirer_mise_a_disposition_for_actor(&acteur(&se), id, &b.motif)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(RetraitDto {
        ouvert_avant: ouvert,
    }))
}

async fn rendre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifDto>,
) -> Res<(StatusCode, Json<MiseADispositionDto>)> {
    let mad = s
        .ent
        .rendre_mise_a_disposition_for_actor(&acteur(&se), id, &b.motif)
        .await
        .map_err(map_db)?;
    Ok((
        StatusCode::CREATED,
        Json(MiseADispositionDto {
            mise_a_disposition_id: mad,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_destinataire_se_lit_comme_ecrit_par_le_web() {
        let id = Uuid::from_u128(7);
        let j = serde_json::json!({ "destinataire": { "type": "eleve", "id": id } });
        let b: MettreADispositionDto = serde_json::from_value(j).unwrap();
        assert_eq!(b.destinataire, DestinataireDto::Eleve(id));
        let inconnu = serde_json::json!({ "destinataire": { "type": "tiers", "id": id } });
        assert!(serde_json::from_value::<MettreADispositionDto>(inconnu).is_err());
    }

    #[test]
    fn un_filtre_vide_ne_filtre_rien_et_une_famille_blanche_est_ignoree() {
        let f: FiltreCoffreDto = serde_json::from_value(serde_json::json!({})).unwrap();
        let f = filtre(f);
        assert!(f.eleve_id.is_none() && !f.pour_moi && f.annee.is_none() && f.famille.is_none());
        let f = filtre(FiltreCoffreDto {
            famille: Some("  ".into()),
            ..Default::default()
        });
        assert!(f.famille.is_none());
    }

    #[test]
    fn le_fichier_est_une_piece_jointe_sans_cache_ni_interpretation() {
        let r = fichier(vec![1, 2], "doc ../é.pdf", "application/pdf").unwrap();
        let h = r.headers();
        assert_eq!(h[header::CACHE_CONTROL], "no-store");
        assert_eq!(h[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        let d = h[header::CONTENT_DISPOSITION].to_str().unwrap();
        let nom = d
            .strip_prefix("attachment; filename=\"")
            .and_then(|x| x.strip_suffix('"'))
            .expect("pièce jointe");
        assert_eq!(nom, "doc_..__.pdf");
        assert!(!nom.contains('/') && !nom.contains(' '), "{nom}");
    }
}
