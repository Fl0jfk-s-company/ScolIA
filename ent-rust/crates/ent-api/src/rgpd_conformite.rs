//! Socle 27, paliers G1, G2 et G9 : **registre des traitements**, **durées de conservation**, **analyse d'impact** et
//! mentions d'information.
//!
//! Lecture : `conformite.lire`. Compléter : `conformite.gerer`, `soustraitants.gerer`, `conservation.regles.proposer`.
//! Valider : `conformite.valider`, `conservation.regles.valider`. Chaque droit est contrôlé par le service ;
//! l'établissement vient de la session, jamais de la requête.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use ent_db::conformite_aipd::{
    EtatAipd, Questionnaire, RevueEnregistree, SaisiePointRevue, ValeurReponse,
};
use ent_db::conservation_regles::Politique;
use ent_db::gouvernance_rgpd::{Mention, SousTraitants};
use ent_db::registre_rgpd::{LigneJournalRegistre, Registre, SaisieFiche, TRAITEMENTS_BASE};
use ent_types::rgpd_conformite::*;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/rgpd/conformite", get(tableau))
        .route("/rgpd/vos-donnees", get(vos_donnees))
        .route("/rgpd/pourquoi/{cible}", get(pourquoi))
        .route("/rgpd/revue-annuelle", get(revue).post(enregistrer_revue))
        .route("/rgpd/rapport-annuel", get(rapport))
        .route("/rgpd/conformite/documents/{code}", post(document))
        .route("/rgpd/conformite/statut", put(statut))
        .route("/rgpd/registre", get(registre))
        .route("/rgpd/registre/registre.pdf", get(registre_pdf))
        .route("/rgpd/registre/historique", get(historique))
        .route("/rgpd/registre/propositions", post(accepter))
        .route("/rgpd/registre/validation", post(valider_registre))
        .route("/rgpd/registre/hors-scolia", post(ajouter_local))
        .route("/rgpd/registre/hors-scolia/{code}", delete(retirer_local))
        .route("/rgpd/registre/fiches/{code}", post(enregistrer_fiche))
        .route(
            "/rgpd/registre/fiches/{code}/destinataires",
            post(ajouter_destinataire),
        )
        .route(
            "/rgpd/registre/fiches/{code}/destinataires/retrait",
            post(retirer_destinataire),
        )
        .route(
            "/rgpd/sous-traitants",
            get(sous_traitants).post(ajouter_sous_traitant),
        )
        .route("/rgpd/sous-traitants/retrait", post(retirer_sous_traitant))
        .route(
            "/rgpd/sous-traitants/annonces/{id}/objection",
            post(objecter),
        )
        .route("/rgpd/durees", get(durees))
        .route("/rgpd/durees/chargement", post(charger_durees))
        .route("/rgpd/durees/validation", post(valider_durees))
        .route("/rgpd/durees/{code}", post(ajuster_duree))
        .route("/rgpd/analyse-impact", get(analyse))
        .route("/rgpd/analyse-impact/reponses", post(repondre))
        .route("/rgpd/analyse-impact/redaction", post(rediger))
        .route("/rgpd/analyse-impact/traitements", post(lier))
        .route("/rgpd/analyse-impact/validation", post(valider_analyse))
        .route("/rgpd/mentions", get(mentions))
        .route("/rgpd/mentions/{public}/publication", post(publier_mention))
}

/// Ces écritures répondent par la page à jour : qui ne peut pas la lire est refusé **avant** d'écrire, jamais après.
async fn peut_lire(s: &AppState, se: &EntSession) -> Res<()> {
    s.ent
        .gouvernance(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(|_| ())
        .map_err(map_db)
}

// ───────────────────────────── Vue d'ensemble ─────────────────────────────

async fn tableau(State(s): State<AppState>, se: EntSession) -> Res<Json<TableauConformiteDto>> {
    let (etab, user, role) = (se.etablissement_id, se.user_id, se.role.as_str());
    let e = s
        .ent
        .points_ouverts(etab, user, role)
        .await
        .map_err(map_db)?;
    let documents = s
        .ent
        .documents_conformite(etab, user, role)
        .await
        .map_err(map_db)?;
    Ok(Json(TableauConformiteDto {
        etat: EtatConformiteDto {
            pret: e.pret,
            points: e
                .points
                .into_iter()
                .map(|p| PointOuvertDto {
                    code: p.code.into(),
                    gravite: match p.gravite {
                        ent_db::gouvernance_rgpd::Gravite::Bloquant => "bloquant".into(),
                        ent_db::gouvernance_rgpd::Gravite::Avertissement => "avertissement".into(),
                    },
                    libelle: p.libelle,
                })
                .collect(),
            texte: e.texte,
        },
        documents: documents
            .into_iter()
            .map(|(code, libelle, etat)| DocumentConformiteDto {
                code,
                libelle,
                etat,
            })
            .collect(),
    }))
}

async fn document(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(b): Json<DocumentBody>,
) -> Res<Json<TableauConformiteDto>> {
    peut_lire(&s, &se).await?;
    s.ent
        .marquer_document(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &code,
            &b.etat,
            b.raison.as_deref(),
        )
        .await
        .map_err(map_db)?;
    tableau(State(s), se).await
}

async fn statut(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<StatutEtablissementBody>,
) -> Res<Json<Politique>> {
    peut_lire(&s, &se).await?;
    s.ent
        .definir_statut_etablissement(se.etablissement_id, se.user_id, &se.role, &b.profil)
        .await
        .map_err(map_db)?;
    durees(State(s), se).await
}

// ───────────────────────────── Registre ─────────────────────────────

/// Relève d'abord ce qui a changé depuis la dernière validation : personne n'a de contrôle à lancer.
async fn registre(State(s): State<AppState>, se: EntSession) -> Res<Json<Registre>> {
    let (etab, user, role) = (se.etablissement_id, se.user_id, se.role.as_str());
    s.ent
        .detecter_ecarts(etab, user, role)
        .await
        .map_err(map_db)?;
    Ok(Json(
        s.ent
            .registre_genere(etab, user, role)
            .await
            .map_err(map_db)?,
    ))
}

async fn historique(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<LigneJournalRegistre>>> {
    Ok(Json(
        s.ent
            .journal_registre(se.etablissement_id, se.user_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn registre_pdf(State(s): State<AppState>, se: EntSession) -> Res<impl IntoResponse> {
    let corps = s
        .ent
        .registre_pdf(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"registre-traitements.pdf\"",
            ),
            (header::CACHE_CONTROL, "no-store"),
        ],
        corps,
    ))
}

async fn accepter(State(s): State<AppState>, se: EntSession) -> Res<Json<Registre>> {
    peut_lire(&s, &se).await?;
    s.ent
        .accepter_propositions_registre(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    registre(State(s), se).await
}

async fn valider_registre(State(s): State<AppState>, se: EntSession) -> Res<Json<Registre>> {
    peut_lire(&s, &se).await?;
    s.ent
        .valider_registre(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    registre(State(s), se).await
}

async fn enregistrer_fiche(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(b): Json<FicheBody>,
) -> Res<Json<Registre>> {
    peut_lire(&s, &se).await?;
    let f = SaisieFiche {
        finalite: b.finalite.as_deref(),
        base_legale: &b.base_legale,
        motif: b.motif.as_deref(),
        responsable: &b.responsable,
        responsable_libelle: b.responsable_libelle.as_deref(),
    };
    s.ent
        .enregistrer_fiche(se.etablissement_id, se.user_id, &se.role, &code, f)
        .await
        .map_err(map_db)?;
    registre(State(s), se).await
}

async fn ajouter_local(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<TraitementLocalBody>,
) -> Res<(StatusCode, Json<Registre>)> {
    peut_lire(&s, &se).await?;
    s.ent
        .ajouter_traitement_local(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &b.libelle,
            &b.finalite,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, registre(State(s), se).await?))
}

async fn retirer_local(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
) -> Res<Json<Registre>> {
    peut_lire(&s, &se).await?;
    s.ent
        .retirer_traitement_local(se.etablissement_id, se.user_id, &se.role, &code)
        .await
        .map_err(map_db)?;
    registre(State(s), se).await
}

async fn ajouter_destinataire(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(b): Json<DestinataireBody>,
) -> Res<Json<Registre>> {
    peut_lire(&s, &se).await?;
    s.ent
        .declarer_destinataire_externe(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &code,
            &b.libelle,
            &b.nature,
        )
        .await
        .map_err(map_db)?;
    registre(State(s), se).await
}

async fn retirer_destinataire(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(b): Json<DestinataireRetraitBody>,
) -> Res<Json<Registre>> {
    peut_lire(&s, &se).await?;
    s.ent
        .retirer_destinataire_externe(se.etablissement_id, se.user_id, &se.role, &code, &b.libelle)
        .await
        .map_err(map_db)?;
    registre(State(s), se).await
}

async fn sous_traitants(State(s): State<AppState>, se: EntSession) -> Res<Json<SousTraitants>> {
    Ok(Json(
        s.ent
            .sous_traitants(se.etablissement_id, se.user_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn ajouter_sous_traitant(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<SousTraitantLocalDto>,
) -> Res<(StatusCode, Json<SousTraitants>)> {
    peut_lire(&s, &se).await?;
    s.ent
        .declarer_soustraitant_local(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &b.nom,
            &b.service,
            b.region.as_deref(),
            b.accord_connu,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, sous_traitants(State(s), se).await?))
}

async fn retirer_sous_traitant(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<SousTraitantRetraitBody>,
) -> Res<Json<SousTraitants>> {
    peut_lire(&s, &se).await?;
    s.ent
        .retirer_soustraitant_local(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &b.nom,
            &b.service,
        )
        .await
        .map_err(map_db)?;
    sous_traitants(State(s), se).await
}

async fn objecter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ObjectionBody>,
) -> Res<Json<SousTraitants>> {
    peut_lire(&s, &se).await?;
    s.ent
        .objecter_annonce(se.etablissement_id, se.user_id, &se.role, id, &b.motif)
        .await
        .map_err(map_db)?;
    sous_traitants(State(s), se).await
}

// ───────────────────────────── Durées de conservation ─────────────────────────────

async fn durees(State(s): State<AppState>, se: EntSession) -> Res<Json<Politique>> {
    Ok(Json(
        s.ent
            .politique_conservation(se.etablissement_id, se.user_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn charger_durees(State(s): State<AppState>, se: EntSession) -> Res<Json<Politique>> {
    peut_lire(&s, &se).await?;
    s.ent
        .charger_catalogue_conservation(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    durees(State(s), se).await
}

async fn ajuster_duree(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(b): Json<AjusterDureeBody>,
) -> Res<Json<Politique>> {
    peut_lire(&s, &se).await?;
    s.ent
        .ajuster_regle_conservation(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &code,
            b.utilite_mois,
            b.intermediaire_mois,
            None,
            &b.motif,
        )
        .await
        .map_err(map_db)?;
    durees(State(s), se).await
}

async fn valider_durees(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ValiderDureesBody>,
) -> Res<Json<Politique>> {
    peut_lire(&s, &se).await?;
    let vues: Vec<(&str, Option<i32>)> = b
        .durees
        .iter()
        .map(|d| (d.code.as_str(), Some(d.version)))
        .collect();
    s.ent
        .valider_regles_vues(se.etablissement_id, se.user_id, &se.role, &vues)
        .await
        .map_err(map_db)?;
    durees(State(s), se).await
}

// ───────────────────────────── Analyse d'impact ─────────────────────────────

/// Même forme que `AnalyseImpactDto`, sans recopier les structures du service.
#[derive(Serialize)]
struct AnalyseImpact {
    questionnaire: Questionnaire,
    analyse: EtatAipd,
    fiches: Vec<(String, String)>,
}

async fn analyse(State(s): State<AppState>, se: EntSession) -> Res<Json<AnalyseImpact>> {
    let (etab, user, role) = (se.etablissement_id, se.user_id, se.role.as_str());
    Ok(Json(AnalyseImpact {
        questionnaire: s
            .ent
            .questionnaire_conformite(etab, user, role)
            .await
            .map_err(map_db)?,
        analyse: s.ent.etat_aipd(etab, user, role).await.map_err(map_db)?,
        fiches: TRAITEMENTS_BASE
            .iter()
            .map(|b| (b.code.into(), b.libelle.into()))
            .collect(),
    }))
}

async fn repondre(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ReponseBody>,
) -> Res<Json<AnalyseImpact>> {
    peut_lire(&s, &se).await?;
    let valeur = b.valeur.map(|v| match v {
        ValeurReponseDto::Code(c) => ValeurReponse::Code(c),
        ValeurReponseDto::Texte(t) => ValeurReponse::Texte(t),
        ValeurReponseDto::Nombre(n) => ValeurReponse::Nombre(n),
    });
    s.ent
        .repondre_question(se.etablissement_id, se.user_id, &se.role, &b.code, valeur)
        .await
        .map_err(map_db)?;
    analyse(State(s), se).await
}

async fn rediger(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<RedactionBody>,
) -> Res<Json<AnalyseImpact>> {
    peut_lire(&s, &se).await?;
    let (etab, user, role) = (se.etablissement_id, se.user_id, se.role.as_str());
    // L'analyse couvre des fiches du registre : elles existent dès la première rédaction.
    s.ent
        .initialiser_registre(etab, user, role)
        .await
        .map_err(map_db)?;
    s.ent
        .rediger_aipd(etab, user, role, b.mesures_locales.as_deref())
        .await
        .map_err(map_db)?;
    analyse(State(s), se).await
}

async fn lier(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<LierTraitementBody>,
) -> Res<Json<AnalyseImpact>> {
    peut_lire(&s, &se).await?;
    s.ent
        .lier_traitement_aipd(se.etablissement_id, se.user_id, &se.role, &b.code, b.lier)
        .await
        .map_err(map_db)?;
    analyse(State(s), se).await
}

async fn valider_analyse(State(s): State<AppState>, se: EntSession) -> Res<Json<AnalyseImpact>> {
    peut_lire(&s, &se).await?;
    s.ent
        .valider_aipd(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    analyse(State(s), se).await
}

// ───────────────────────────── Mentions d'information ─────────────────────────────

async fn mentions(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<Mention>>> {
    Ok(Json(
        s.ent
            .mentions_generees(se.etablissement_id, se.user_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn publier_mention(
    State(s): State<AppState>,
    se: EntSession,
    Path(public): Path<String>,
) -> Res<Json<Mention>> {
    Ok(Json(
        s.ent
            .publier_mention(se.etablissement_id, se.user_id, &se.role, &public)
            .await
            .map_err(map_db)?,
    ))
}

// ───────────────────────────── Vos données, pourquoi, revue et rapport annuels ─────────────────────────────

/// Aucun droit particulier : chacun lit ce que l'établissement fait des données de son public (rôle de la session).
async fn vos_donnees(State(s): State<AppState>, se: EntSession) -> Res<Json<VosDonneesDto>> {
    let p = s
        .ent
        .vos_donnees(se.etablissement_id, &se.role)
        .await
        .map_err(map_db)?;
    Ok(Json(VosDonneesDto {
        dpo_contact: p.dpo_contact,
        rubriques: p
            .rubriques
            .into_iter()
            .map(|r| SectionMentionDto {
                titre: r.titre,
                lignes: r.lignes,
            })
            .collect(),
        droits: p.droits,
        avertissement: p.avertissement,
    }))
}

async fn pourquoi(
    State(s): State<AppState>,
    se: EntSession,
    Path(cible): Path<String>,
) -> Res<Json<PourquoiDto>> {
    let e = s
        .ent
        .pourquoi_garde_t_on(se.etablissement_id, se.user_id, &se.role, &cible)
        .await
        .map_err(map_db)?;
    Ok(Json(PourquoiDto { texte: e.texte }))
}

fn revue_faite(r: RevueEnregistree) -> RevueFaiteDto {
    RevueFaiteDto {
        faite_le: r.faite_le,
        observations: r.observations,
        points: r
            .points
            .into_iter()
            .map(|p| PointRevueDto {
                code: p.code,
                constat: p.constat,
                commentaire: p.commentaire,
            })
            .collect(),
    }
}

async fn revue(State(s): State<AppState>, se: EntSession) -> Res<Json<RevueAnnuelleDto>> {
    let p = s
        .ent
        .preparer_revue_annuelle(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    Ok(Json(RevueAnnuelleDto {
        annee_scolaire: p.annee_scolaire,
        faits: p
            .faits
            .into_iter()
            .map(|f| FaitRevueDto {
                code: f.code.into(),
                libelle: f.libelle.into(),
                constats: f.constats,
            })
            .collect(),
        faite: p.faite.map(revue_faite),
    }))
}

async fn enregistrer_revue(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<RevueAnnuelleBody>,
) -> Res<Json<RevueAnnuelleDto>> {
    peut_lire(&s, &se).await?;
    let points: Vec<SaisiePointRevue<'_>> = b
        .points
        .iter()
        .map(|p| SaisiePointRevue {
            code: &p.code,
            constat: &p.constat,
            commentaire: p.commentaire.as_deref(),
        })
        .collect();
    s.ent
        .enregistrer_revue_annuelle(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &points,
            b.observations.as_deref(),
        )
        .await
        .map_err(map_db)?;
    revue(State(s), se).await
}

#[derive(serde::Deserialize)]
struct AnneeQuery {
    annee: Option<i32>,
}

async fn rapport(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<AnneeQuery>,
) -> Res<Json<RapportAnnuelDto>> {
    let r = s
        .ent
        .rapport_annuel_conformite(se.etablissement_id, se.user_id, &se.role, q.annee)
        .await
        .map_err(map_db)?;
    Ok(Json(RapportAnnuelDto {
        annee_scolaire: r.annee_scolaire,
        texte: r.texte,
        fiches_actives: r.fiches_actives,
        fiches_validees: r.fiches_validees,
        regles_validees: r.regles_validees,
        regles_total: r.regles_total,
        mentions_publiees: r.mentions_publiees,
        demandes_recues: r.demandes_recues,
        demandes_closes: r.demandes_closes,
        demandes_hors_delai: r.demandes_hors_delai,
        demandes_en_cours: r.demandes_en_cours,
        soustraitants_plateforme: r.soustraitants_plateforme,
        soustraitants_locaux: r.soustraitants_locaux,
        aipd: r.aipd,
        revue_faite: r.revue_faite,
    }))
}
