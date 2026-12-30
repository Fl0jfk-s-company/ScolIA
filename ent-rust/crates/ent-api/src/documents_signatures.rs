//! Socle 7, lots D2, D3, D6 et D12 : le libre-service des familles, les gestes sur un document émis (annulation,
//! réémission), la signature (mes documents, parapheur, passkey, code) et le suivi des circuits.
//!
//! L'établissement et l'acteur viennent de la session, jamais du corps. Aucune règle ici : `ent-db` relit à chaque
//! appel les droits, le lien et l'état. Aucune route sans session ; réponses jamais gardées en cache.

use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::documents_repo::DocumentEmis;
use ent_db::documents_signature::{HorodatageAucun, Ordre, RoleSignataire};
use ent_db::documents_signature_repo::{
    DemandeCircuit, LigneASigner, PieceCircuit, SignataireDemande, VueCircuit,
};
use ent_db::documents_signature_signer::{
    ConstatGuichet, ContexteSignature, DecisionPapier, SignatureFaite,
};
use ent_db::Acteur;
use ent_types::documents_signature::{
    AgentSignataireDto, BilanRelanceDto, CircuitDto, CircuitLanceDto, ConstatFaitDto,
    ConstatGuichetDto, ControlerPapierDto, DefiCodeDto, DefiPasskeyDocumentDto,
    DemandeLibreServiceDto, DeposerPapierDto, DocumentDemandeDto, EnfantLibreServiceDto,
    LancerCircuitDto, LigneASignerDto, MotifSignatureDto, NatureLibreServiceDto,
    OffreLibreServiceDto, ProlongerCircuitDto, ReglageLibreServiceDto, RelanceDto,
    RemplacerSignataireDto, SignataireDto, SignatureFaiteDto, SignerCodeDto, SignerPasskeyDto,
    VerificationSignaturesDto,
};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::moteur_documents::MoteurDocuments;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/documents/libre-service", get(offre).post(demander))
        .route(
            "/documents/libre-service/reglages",
            get(reglages).put(regler),
        )
        .route(
            "/documents/attestations-inscription/{eleve_id}",
            post(attestation_inscription),
        )
        .route("/documents/non-ouverts/relance", post(relancer))
        .route("/documents/{id}/annulation", post(annuler))
        .route("/documents/{id}/reemission", post(reemettre))
        .route(
            "/documents/{id}/circuits",
            get(circuits_du_document).post(lancer),
        )
        .route("/signatures/a-signer", get(a_signer))
        .route("/signatures/parapheur", get(parapheur))
        .route("/signatures/agents", get(agents))
        .route("/signatures/circuits/{id}", get(circuit))
        .route(
            "/signatures/circuits/{id}/annulation",
            post(annuler_circuit),
        )
        .route("/signatures/circuits/{id}/verification", get(verifier))
        .route("/signatures/circuits/{id}/pieces/{piece}", get(piece))
        .route("/signatures/signataires/{id}/document", get(version))
        .route("/signatures/signataires/{id}/refus", post(refuser))
        .route("/signatures/signataires/{id}/defi", post(defi_passkey))
        .route("/signatures/signataires/{id}/code", post(envoyer_code))
        .route(
            "/signatures/signataires/{id}/code/verification",
            post(signer_code),
        )
        .route("/signatures/passkey", post(signer_passkey))
        .route("/signatures/circuits/{id}/prolongation", post(prolonger))
        .route("/signatures/signataires/{id}/remplacement", post(remplacer))
        .route(
            "/signatures/signataires/{id}/guichet/code",
            post(code_guichet),
        )
        .route("/signatures/signataires/{id}/guichet", post(constater))
        .route(
            "/signatures/signataires/{id}/papier",
            get(lire_papier)
                .post(deposer_papier)
                .layer(DefaultBodyLimit::max(PAPIER_CORPS_MAX)),
        )
        .route(
            "/signatures/signataires/{id}/papier/controle",
            post(controler_papier),
        )
}

/// 15 Mio de scan en base64.
const PAPIER_CORPS_MAX: usize = 21 * 1024 * 1024;

async fn prolonger(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ProlongerCircuitDto>,
) -> Res<StatusCode> {
    s.ent
        .prolonger_circuit_for_actor(&acteur(&se), id, b.echeance)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remplacer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RemplacerSignataireDto>,
) -> Res<StatusCode> {
    s.ent
        .remplacer_signataire_for_actor(
            &acteur(&se),
            id,
            SignataireDemande::agent(RoleSignataire::Etablissement, b.agent_id),
            &b.motif,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn code_guichet(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Response> {
    let d = s
        .ent
        .demander_code_guichet_document_for_actor(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(DefiCodeDto {
        defi_id: d.defi_id,
        canal_masque: d.canal_masque,
        intention: d.intention,
    }))
}

fn fait(f: SignatureFaite) -> ConstatFaitDto {
    ConstatFaitDto {
        circuit_complet: f.circuit_complet,
        avertissement: f.avertissement,
    }
}

async fn constater(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConstatGuichetDto>,
) -> Res<Response> {
    let m = MoteurDocuments::depuis_env();
    let ctx = ContexteSignature {
        moteur: m.moteur(),
        horodatage: &HorodatageAucun,
    };
    let confirmation = match (b.defi_id, b.code) {
        (Some(d), Some(c)) if !c.trim().is_empty() => Some((d, c.trim().to_string())),
        _ => None,
    };
    let f = s
        .ent
        .constater_guichet_for_actor(
            &acteur(&se),
            &ctx,
            ConstatGuichet {
                signataire_id: id,
                identite_vue: b.identite_vue,
                trace: None,
                confirmation,
            },
        )
        .await
        .map_err(map_db)?;
    Ok(sans_cache(fait(f)))
}

async fn deposer_papier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeposerPapierDto>,
) -> Res<StatusCode> {
    let octets = base64::Engine::decode(
        &base64::engine::general_purpose::STANDARD,
        b.fichier_base64.trim(),
    )
    .map_err(|_| {
        (
            StatusCode::BAD_REQUEST,
            "fichier illisible (base64 attendu)".to_string(),
        )
    })?;
    s.ent
        .deposer_papier_for_actor(&acteur(&se), id, &octets)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn lire_papier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Response> {
    let octets = s
        .ent
        .lire_papier_for_actor(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(pdf(octets, "inline; filename=\"papier-signe.pdf\""))
}

async fn controler_papier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ControlerPapierDto>,
) -> Res<StatusCode> {
    let m = MoteurDocuments::depuis_env();
    let ctx = ContexteSignature {
        moteur: m.moteur(),
        horodatage: &HorodatageAucun,
    };
    let decision = if b.valider {
        DecisionPapier::Valider
    } else {
        DecisionPapier::Refuser(b.motif.unwrap_or_default())
    };
    s.ent
        .controler_papier_for_actor(&acteur(&se), &ctx, id, decision)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

fn acteur(se: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    }
}

fn sans_cache<T: serde::Serialize>(j: T) -> Response {
    let mut r = Json(j).into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// PDF d'un document à lire avant de signer, ou d'une pièce de circuit : jamais en cache ni interprété autrement.
fn pdf(octets: Vec<u8>, nom: &'static str) -> Response {
    let mut r = Response::new(Body::from(octets));
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    h.insert(header::CONTENT_DISPOSITION, HeaderValue::from_static(nom));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    r
}

async fn offre(State(s): State<AppState>, se: EntSession) -> Res<Response> {
    let o = s
        .ent
        .offre_libre_service_for_actor(&acteur(&se))
        .await
        .map_err(map_db)?;
    Ok(sans_cache(OffreLibreServiceDto {
        enfants: o
            .enfants
            .into_iter()
            .map(|e| EnfantLibreServiceDto {
                eleve_id: e.eleve_id,
                nom: e.nom,
                prenom: e.prenom,
            })
            .collect(),
        natures: o
            .natures
            .into_iter()
            .map(|n| NatureLibreServiceDto {
                nature_code: n.nature_code.to_string(),
                libelle: n.libelle.to_string(),
                ouvert: n.ouvert,
            })
            .collect(),
    }))
}

async fn demander(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DemandeLibreServiceDto>,
) -> Res<Response> {
    let moteur = MoteurDocuments::depuis_env();
    let id = s
        .ent
        .demander_en_libre_service_for_actor(
            &acteur(&se),
            &b.nature_code,
            b.eleve_id,
            &moteur.moteur(),
        )
        .await
        .map_err(map_db)?;
    Ok(sans_cache(DocumentDemandeDto { document_id: id }))
}

async fn reglages(State(s): State<AppState>, se: EntSession) -> Res<Response> {
    let l = s
        .ent
        .reglages_libre_service_for_actor(&acteur(&se))
        .await
        .map_err(map_db)?;
    Ok(sans_cache(
        l.into_iter()
            .map(|n| NatureLibreServiceDto {
                nature_code: n.nature_code.to_string(),
                libelle: n.libelle.to_string(),
                ouvert: n.ouvert,
            })
            .collect::<Vec<_>>(),
    ))
}

async fn regler(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ReglageLibreServiceDto>,
) -> Res<StatusCode> {
    s.ent
        .regler_libre_service_for_actor(&acteur(&se), &b.nature_code, b.actif)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Réponse d'une émission au comptoir : le PDF pour impression et s'il a été déposé dans un espace.
async fn remettre(
    s: &AppState,
    se: &EntSession,
    emis: DocumentEmis,
    prefixe: &str,
) -> Res<Response> {
    let a = acteur(se);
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
        "document_id": emis.document_id,
        "nom": format!("{prefixe}-{}.pdf", emis.numero_affiche.replace('/', "-")),
        "pdf_base64": base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &lu.octets),
    })))
}

async fn attestation_inscription(
    State(s): State<AppState>,
    se: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Response> {
    let moteur = MoteurDocuments::depuis_env();
    let emis = s
        .ent
        .emettre_attestation_inscription_for_actor(&acteur(&se), eleve_id, &moteur.moteur())
        .await
        .map_err(map_db)?;
    remettre(&s, &se, emis, "attestation-inscription").await
}

async fn relancer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<RelanceDto>,
) -> Res<Response> {
    let r = s
        .ent
        .relancer_non_ouverts_for_actor(&acteur(&se), &b.famille)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(BilanRelanceDto {
        relances: r.relances,
        deja_relances: r.deja_relances,
        sans_adresse: r.sans_adresse,
    }))
}

async fn annuler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifSignatureDto>,
) -> Res<StatusCode> {
    s.ent
        .annuler_document_for_actor(&acteur(&se), id, &b.motif)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn reemettre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifSignatureDto>,
) -> Res<Response> {
    let moteur = MoteurDocuments::depuis_env();
    let emis = s
        .ent
        .reemettre_attestation_for_actor(&acteur(&se), id, &b.motif, &moteur.moteur())
        .await
        .map_err(map_db)?;
    remettre(&s, &se, emis, "document-corrige").await
}

async fn lancer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<LancerCircuitDto>,
) -> Res<(StatusCode, Json<CircuitLanceDto>)> {
    if b.agents_etablissement.len() > 4 {
        return Err((StatusCode::BAD_REQUEST, "trop de signataires".into()));
    }
    let lance = s
        .ent
        .lancer_circuit_for_actor(
            &acteur(&se),
            DemandeCircuit {
                document_id: id,
                ordre: Some(if b.sequentiel {
                    Ordre::Sequentiel
                } else {
                    Ordre::Parallele
                }),
                echeance: b.echeance,
                titulaires_de_l_eleve: b.titulaires,
                signataires: b
                    .agents_etablissement
                    .into_iter()
                    .map(|ag| SignataireDemande::agent(RoleSignataire::Etablissement, ag))
                    .collect(),
            },
        )
        .await
        .map_err(map_db)?;
    Ok((
        StatusCode::CREATED,
        Json(CircuitLanceDto {
            circuit_id: lance.circuit_id,
            signataires: lance.signataires.len(),
        }),
    ))
}

fn circuit_dto(c: VueCircuit) -> CircuitDto {
    CircuitDto {
        id: c.id,
        document_id: c.document_id,
        nature_code: c.nature_code,
        etat: c.etat,
        echeance: c.echeance,
        complet: c.complet,
        pdf_signe: c.pdf_signe_sha256.is_some(),
        preuve: c.preuve_sha256.is_some(),
        signataires: c
            .signataires
            .into_iter()
            .map(|s| SignataireDto {
                id: s.id,
                rang: s.rang,
                role: s.role,
                libelle_role: s.libelle_role,
                nom: s.nom,
                etat: s.etat,
                requis: s.requis,
                niveau_obtenu: s.niveau_obtenu,
                methode: s.methode,
                modes: s.modes,
            })
            .collect(),
    }
}

async fn circuits_du_document(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Response> {
    let l = s
        .ent
        .circuits_du_document_for_actor(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(
        l.into_iter().map(circuit_dto).collect::<Vec<_>>(),
    ))
}

async fn circuit(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Response> {
    let c = s
        .ent
        .circuit_for_actor(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(circuit_dto(c)))
}

async fn annuler_circuit(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifSignatureDto>,
) -> Res<StatusCode> {
    s.ent
        .annuler_circuit_for_actor(&acteur(&se), id, &b.motif)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn verifier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Response> {
    let r = s
        .ent
        .verifier_signatures_for_actor(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(VerificationSignaturesDto {
        nb_signatures: r.nb_signatures,
        conforme: r.chaine_valide && r.empreinte_version_conforme && r.liens_conformes,
    }))
}

async fn piece(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, piece)): Path<(Uuid, String)>,
) -> Res<Response> {
    let (p, nom) = match piece.as_str() {
        "signe" => (
            PieceCircuit::PdfSigne,
            "attachment; filename=\"document-signe.pdf\"",
        ),
        "preuve" => (
            PieceCircuit::Preuve,
            "attachment; filename=\"dossier-de-preuve.pdf\"",
        ),
        _ => return Err((StatusCode::NOT_FOUND, "pièce inconnue".into())),
    };
    let octets = s
        .ent
        .lire_piece_circuit_for_actor(&acteur(&se), id, p)
        .await
        .map_err(map_db)?;
    Ok(pdf(octets, nom))
}

fn lignes(l: Vec<LigneASigner>) -> Vec<LigneASignerDto> {
    l.into_iter()
        .map(|x| LigneASignerDto {
            signataire_id: x.signataire_id,
            circuit_id: x.circuit_id,
            document_id: x.document_id,
            nature_code: x.nature_code,
            titre: x.titre,
            role: x.role,
            echeance: x.echeance,
            modes: x.modes,
            formule_delegation: x.formule_delegation,
        })
        .collect()
}

async fn a_signer(State(s): State<AppState>, se: EntSession) -> Res<Response> {
    let l = s
        .ent
        .mes_documents_a_signer_for_actor(&acteur(&se))
        .await
        .map_err(map_db)?;
    Ok(sans_cache(lignes(l)))
}

async fn parapheur(State(s): State<AppState>, se: EntSession) -> Res<Response> {
    let l = s
        .ent
        .parapheur_for_actor(&acteur(&se))
        .await
        .map_err(map_db)?;
    Ok(sans_cache(lignes(l)))
}

async fn agents(State(s): State<AppState>, se: EntSession) -> Res<Response> {
    let l = s
        .ent
        .agents_signataires_for_actor(&acteur(&se))
        .await
        .map_err(map_db)?;
    Ok(sans_cache(
        l.into_iter()
            .map(|(agent_id, nom)| AgentSignataireDto { agent_id, nom })
            .collect::<Vec<_>>(),
    ))
}

async fn version(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Response> {
    let octets = s
        .ent
        .lire_version_a_signer_for_actor(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(pdf(
        octets,
        "attachment; filename=\"document-a-signer.pdf\"",
    ))
}

async fn refuser(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifSignatureDto>,
) -> Res<StatusCode> {
    s.ent
        .refuser_signature_for_actor(&acteur(&se), id, Some(b.motif.as_str()))
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn defi_passkey(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Response> {
    let d = s
        .ent
        .demarrer_signature_passkey_for_actor(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(DefiPasskeyDocumentDto {
        defi_id: d.defi_id,
        intention: d.intention,
        empreinte: d.empreinte,
        options: d.options,
    }))
}

fn faite(f: SignatureFaite) -> Response {
    sans_cache(SignatureFaiteDto {
        circuit_complet: f.circuit_complet,
        avertissement: f.avertissement,
    })
}

async fn signer_passkey(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<SignerPasskeyDto>,
) -> Res<Response> {
    let credential: ent_auth::PublicKeyCredential =
        serde_json::from_value(b.credential).map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "réponse de passkey illisible".to_string(),
            )
        })?;
    let m = MoteurDocuments::depuis_env();
    let ctx = ContexteSignature {
        moteur: m.moteur(),
        horodatage: &HorodatageAucun,
    };
    let f = s
        .ent
        .signer_passkey_for_actor(&acteur(&se), &ctx, b.defi_id, &credential)
        .await
        .map_err(map_db)?;
    Ok(faite(f))
}

async fn envoyer_code(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Response> {
    let d = s
        .ent
        .demander_code_document_for_actor(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(DefiCodeDto {
        defi_id: d.defi_id,
        canal_masque: d.canal_masque,
        intention: d.intention,
    }))
}

async fn signer_code(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SignerCodeDto>,
) -> Res<Response> {
    let m = MoteurDocuments::depuis_env();
    let ctx = ContexteSignature {
        moteur: m.moteur(),
        horodatage: &HorodatageAucun,
    };
    let f = s
        .ent
        .signer_code_for_actor(&acteur(&se), &ctx, b.defi_id, id, &b.code)
        .await
        .map_err(map_db)?;
    Ok(faite(f))
}
