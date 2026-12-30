//! Import STS-web de la structure (socle 9, lot X6, statut expérimental) :
//! `POST /imports/sts-structure/apercu` (aucune écriture) et `POST /imports/sts-structure/valider`
//! (relit le fichier, crée ce qui manque, rejouable sans doublon).
//!
//! Même chaîne de garde-fous que l'import SIECLE : taille, DTD refusée, UAI du fichier comparée à
//! celle des sites, année du fichier comparée à l'année courante. Le NUMEN et la date de
//! naissance des agents ne sont jamais lus.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use base64::Engine as _;
use ent_db::imports_sts::IssueSts;
use ent_echanges::siecle::{controler_uai, RefusIdentite};
use ent_echanges::sts_structure::{decoder_xml, lire};
use ent_types::imports_sts::{ApercuStsDto, AvertissementStsDto, ImportStsBody, RapportStsDto};

use crate::auth::EntSession;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

/// Taille maximale du fichier décodé.
const XML_MAX: usize = 6 * 1024 * 1024;

fn refus(message: impl Into<String>) -> (StatusCode, String) {
    (StatusCode::UNPROCESSABLE_ENTITY, message.into())
}

pub async fn apercu(
    state: State<AppState>,
    s: EntSession,
    b: Json<ImportStsBody>,
) -> Res<Json<ApercuStsDto>> {
    traiter(state, s, b, false).await
}

pub async fn valider(
    state: State<AppState>,
    s: EntSession,
    b: Json<ImportStsBody>,
) -> Res<Json<ApercuStsDto>> {
    traiter(state, s, b, true).await
}

async fn traiter(
    State(state): State<AppState>,
    s: EntSession,
    Json(b): Json<ImportStsBody>,
    appliquer: bool,
) -> Res<Json<ApercuStsDto>> {
    // Le droit est contrôlé avant tout traitement du fichier.
    let (uai_sites, annee_courante) = state
        .ent
        .contexte_import_siecle_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(crate::inscriptions::map)?;
    // Décodage et analyse hors des fils du serveur : plusieurs mégaoctets de XML.
    let fichier_b64 = b.sts_xml_b64;
    let ent = state.ent.clone();
    let lecture = tokio::task::spawn_blocking(move || {
        let octets = base64::engine::general_purpose::STANDARD
            .decode(fichier_b64.trim())
            .map_err(|_| refus("fichier STS-web : contenu base64 invalide"))?;
        if octets.len() > XML_MAX {
            return Err((
                StatusCode::PAYLOAD_TOO_LARGE,
                "fichier STS-web : fichier trop volumineux (6 Mo au plus)".to_string(),
            ));
        }
        ent.analyser_echange("sts.xml", &octets)
            .map_err(crate::routes::map_db)?;
        let texte = decoder_xml(&octets).map_err(|e| refus(format!("fichier STS-web : {e}")))?;
        lire(&texte).map_err(|e| refus(e.to_string()))
    })
    .await
    .map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "lecture du fichier interrompue".to_string(),
        )
    })??;

    let uai_confirmee = match controler_uai(lecture.rapport.uai.as_deref(), &uai_sites) {
        Ok(c) => c,
        Err(RefusIdentite::UaiEtrangere) => {
            return Err(refus(
                "refusé : ce fichier porte l'UAI d'un autre établissement. Rien n'a été conservé.",
            ))
        }
        Err(RefusIdentite::UaiMalFormee) => return Err(refus("refusé : UAI du fichier illisible")),
    };
    let mut notes = lecture.rapport.notes.clone();
    if lecture.rapport.uai.is_none() {
        notes.push(
            "Le fichier ne porte pas d'UAI : impossible de vérifier qu'il s'agit de votre établissement."
                .into(),
        );
    } else if !uai_confirmee {
        notes.push(
            "L'UAI de l'établissement n'est pas renseignée dans la structure : impossible de vérifier que le fichier est bien le vôtre."
                .into(),
        );
    }
    if let (Some(fichier), Some(courante)) = (lecture.rapport.annee, annee_courante) {
        if fichier != courante && !b.annee_differente_autorisee {
            return Err(refus(format!(
                "refusé : le fichier est de l'année {fichier}-{}, l'année courante est {courante}-{}. \
                 Choisissez « préparer une autre année » pour continuer.",
                fichier + 1,
                courante + 1
            )));
        }
    }

    if lecture.rapport.annee.is_none() {
        notes.push(
            "Le fichier n'indique pas son année scolaire de façon lisible : il sera appliqué à l'année courante, vérifiez que c'est la bonne."
                .into(),
        );
    }

    // Sans année dans le fichier, « autre année » viserait en silence l'année courante.
    if b.annee_differente_autorisee && lecture.rapport.annee.is_none() {
        return Err(refus(
            "refusé : le fichier n'indique pas son année scolaire. Décochez « préparer une autre \
             année » s'il concerne bien l'année courante.",
        ));
    }

    let issue = state
        .ent
        .importer_sts_structure_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &lecture,
            lecture
                .rapport
                .annee
                .filter(|_| b.annee_differente_autorisee),
            appliquer,
        )
        .await
        .map_err(crate::inscriptions::map)?;
    let plan = match issue {
        IssueSts::Plan(p) => p,
        IssueSts::AnneeIntrouvable => {
            return Err(refus(
                "refusé : l'année scolaire du fichier n'existe pas dans l'établissement. \
                 Créez-la d'abord dans la structure.",
            ))
        }
        IssueSts::AnneeCloturee => {
            return Err(refus(
                "refusé : l'année scolaire visée est clôturée, rien n'y est écrit.",
            ))
        }
    };

    let r = lecture.rapport;
    let n = |v: usize| i32::try_from(v).unwrap_or(i32::MAX);
    Ok(Json(ApercuStsDto {
        applique: appliquer,
        rapport: RapportStsDto {
            uai: r.uai,
            uai_confirmee,
            annee: r.annee,
            nb_divisions: n(r.nb_divisions),
            nb_groupes: n(r.nb_groupes),
            nb_matieres: n(r.nb_matieres),
            nb_services: n(r.nb_services),
            nb_enseignants: n(r.nb_enseignants),
            nb_doublons_ignores: n(r.nb_doublons_ignores),
            nb_services_sans_enseignant: n(r.nb_services_sans_enseignant),
            nb_services_sans_cible: n(r.nb_services_sans_cible),
            nb_services_sans_matiere: n(r.nb_services_sans_matiere),
            nb_matieres_inconnues: n(r.nb_matieres_inconnues),
            nb_cibles_inconnues: n(r.nb_cibles_inconnues),
            nb_avertissements: n(r.nb_avertissements),
            avertissements: r
                .avertissements
                .into_iter()
                .map(|a| AvertissementStsDto {
                    code: a.code.into(),
                    message: a.message,
                })
                .collect(),
            notes,
        },
        bilan: plan.bilan,
        structure: plan.structure,
        services: plan.services,
    }))
}
