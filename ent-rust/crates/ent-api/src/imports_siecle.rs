//! Import SIECLE BEE (socle 9, lot X5, statut expérimental) : `POST /imports/siecle`.
//!
//! Le serveur décode les fichiers XML déposés (base64, encodage d'origine conservé), les lit
//! avec `ent-echanges::siecle`, applique les garde-fous d'identité du fichier (UAI, année), puis
//! confie les lignes au moteur d'import existant : prévisualisation sans écriture, rejets ligne à
//! ligne, aucun élève existant modifié. L'application reste `POST /imports/{id}/appliquer`.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use base64::Engine as _;
use ent_echanges::siecle::{
    controler_uai, decoder_xml, lire, vers_csv_scolia, FichiersSiecle, RefusIdentite,
};
use ent_types::inscriptions::{
    ApercuSiecleDto, AvertissementSiecleDto, ImportBody, ImportSiecleBody, RapportSiecleDto,
};

use crate::auth::EntSession;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

/// Taille maximale d'un fichier décodé.
const XML_MAX: usize = 6 * 1024 * 1024;

fn xml(ent: &ent_db::PgEnt, b64: &str, quoi: &str) -> Res<String> {
    let octets = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|_| {
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("{quoi} : contenu base64 invalide"),
            )
        })?;
    if octets.len() > XML_MAX {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            format!("{quoi} : fichier trop volumineux (6 Mo au plus)"),
        ));
    }
    ent.analyser_echange("siecle.xml", &octets).map_err(crate::routes::map_db)?;
    decoder_xml(&octets).map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, format!("{quoi} : {e}")))
}

fn refus(message: impl Into<String>) -> (StatusCode, String) {
    (StatusCode::UNPROCESSABLE_ENTITY, message.into())
}

pub async fn previsualiser(
    State(state): State<AppState>,
    s: EntSession,
    Json(b): Json<ImportSiecleBody>,
) -> Res<(StatusCode, Json<ApercuSiecleDto>)> {
    let (uai_sites, annee_courante) = state
        .ent
        .contexte_import_siecle_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(crate::inscriptions::map)?;
    // Décodage et analyse hors des fils du serveur : plusieurs mégaoctets de XML.
    let (eleves_b64, responsables_b64) = (b.eleves_xml_b64, b.responsables_xml_b64);
    let ent = state.ent.clone();
    let lecture = tokio::task::spawn_blocking(move || {
        let eleves = xml(&ent, &eleves_b64, "fichier des élèves")?;
        let responsables = match responsables_b64
            .as_deref()
            .filter(|r| !r.trim().is_empty())
        {
            Some(r) => Some(xml(&ent, r, "fichier des responsables")?),
            None => None,
        };
        lire(&FichiersSiecle {
            eleves: &eleves,
            responsables: responsables.as_deref(),
        })
        .map_err(|e| refus(e.to_string()))
    })
    .await
    .map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "lecture du fichier interrompue".to_string(),
        )
    })??;
    let mut rapport = lecture.rapport;

    let uai_confirmee = match controler_uai(rapport.uai.as_deref(), &uai_sites) {
        Ok(c) => c,
        Err(RefusIdentite::UaiEtrangere) => {
            return Err(refus(
                "refusé : ce fichier porte l'UAI d'un autre établissement. Rien n'a été conservé.",
            ))
        }
        Err(RefusIdentite::UaiMalFormee) => return Err(refus("refusé : UAI du fichier illisible")),
    };
    if rapport.uai.is_none() {
        rapport.notes.push(
            "Le fichier ne porte pas d'UAI : impossible de vérifier qu'il s'agit de votre établissement."
                .into(),
        );
    } else if !uai_confirmee {
        rapport.notes.push(
            "L'UAI de l'établissement n'est pas renseignée dans la structure : impossible de vérifier que le fichier est bien le vôtre."
                .into(),
        );
    }
    // Le lot ne porte pas d'année : le moteur affecte les élèves aux classes de l'année courante,
    // dès le jour même, et un lot appliqué ne s'annule pas. Toute autre année est donc refusée.
    if let (Some(fichier), Some(courante)) = (rapport.annee, annee_courante) {
        if fichier != courante {
            return Err(refus(format!(
                "refusé : le fichier est de l'année {fichier}-{}, seule l'année courante \
                 ({courante}-{}) peut être importée pour le moment. Rien n'a été conservé.",
                fichier + 1,
                courante + 1
            )));
        }
    }
    if rapport.annee.is_none() {
        rapport.notes.push(
            "Le fichier n'indique pas son année scolaire : vérifiez qu'il s'agit bien de l'année courante."
                .into(),
        );
    }

    let lot = state
        .ent
        .previsualiser_import_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &ImportBody {
                tous_responsables_legaux: false,
                nom_fichier: format!("SIECLE – {}", b.nom_fichier.trim()),
                contenu: vers_csv_scolia(&lecture.eleves),
            },
        )
        .await
        .map_err(crate::inscriptions::map)?;

    let n = |v: usize| i32::try_from(v).unwrap_or(i32::MAX);
    let dto = RapportSiecleDto {
        uai: rapport.uai,
        uai_confirmee,
        annee: rapport.annee,
        nb_eleves_lus: n(rapport.nb_eleves_lus),
        nb_sortis_ignores: n(rapport.nb_sortis_ignores),
        nb_doublons_ignores: n(rapport.nb_doublons_ignores),
        nb_sans_ine: n(rapport.nb_sans_ine),
        nb_sans_division: n(rapport.nb_sans_division),
        nb_sans_responsable: n(rapport.nb_sans_responsable),
        nb_responsables_lus: n(rapport.nb_responsables_lus),
        nb_liens_orphelins: n(rapport.nb_liens_orphelins),
        nb_responsables_en_trop: n(rapport.nb_responsables_en_trop),
        nb_pere: n(rapport.nb_pere),
        nb_mere: n(rapport.nb_mere),
        nb_tuteur: n(rapport.nb_tuteur),
        nb_autre: n(rapport.nb_autre),
        nb_non_legaux: n(rapport.nb_non_legaux),
        nb_legal_a_verifier: n(rapport.nb_legal_a_verifier),
        nb_avertissements: n(rapport.nb_avertissements),
        avertissements: rapport
            .avertissements
            .into_iter()
            .map(|a| AvertissementSiecleDto {
                code: a.code.into(),
                message: a.message,
                eleve_id: a.eleve_id,
            })
            .collect(),
        notes: rapport.notes,
    };
    Ok((
        StatusCode::CREATED,
        Json(ApercuSiecleDto { rapport: dto, lot }),
    ))
}
