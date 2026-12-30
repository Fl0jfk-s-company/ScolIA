//! Socle N1, lot N1-4 : routes JSON des **demandes** (`/demandes…`), traduction HTTP ↔ `ent-db`.
//!
//! * **Aucune route publique** (NJ-88) : toutes exigent une session (`EntSession`) ; le demandeur est la personne de la
//!   session, jamais un champ du corps (NJ-84).
//! * L'autorité est `ent-db` (garde d'accès unique : 404 neutre sans lien, NJ-80/NJ-81) ; la route ne décide d'aucun
//!   droit. Les erreurs sont des phrases fixes (NJ-93).
//! * Aucune route `GET` n'écrit, sauf l'ouverture d'une demande de copies prête par son demandeur (« vue »).
//! * Copies : le fichier est déposé ici (`/demandes/copies/fichiers`), puis cité au dépôt. Socle 15 absent : les heures
//!   vont à l'export de secours.

use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_db::demandes::{ChampType, Issue, RefDemande};
use ent_db::demandes::{
    DemandeDemandeur, DemandeTraitant, DepotDemande, EtatDemande, Geste, RefusDemande, Valeur,
    ValeurSaisie,
};
use ent_db::demandes_hse::{
    DecisionHse, DepotHse, HeuresAbsentes, LigneHse, OptionsDecision, SeanceSaisie,
};
use ent_db::demandes_repro::{
    CibleRepro, DepotRepro, FinitionsRepro, LigneImpression, OeuvreSaisie, ReglageSiteRepro,
};
use ent_db::demandes_service::{FichierJoint, FichierVu};
use ent_types::demandes::{
    AgentChoixDto, AgentCopiesDto, AjoutMembreDto, ChampDepot, ChampGuichet, ClotureDto,
    CompteurCopiesDto, CompteursCopiesDto, CreationServiceDto, DecisionHseDto, DemandeFile,
    DepotCopiesDto, DepotCopiesResultatDto, DepotDemandeDto, DepotHseDto, DetailCopiesDto,
    DossierDto, EffetConservationDto, EnveloppeHseDto, EtapeDto, EtatDemandeDto, FichierCopiesDto,
    FichierCopiesEnvoiDto, FichierDto, FichierEnvoiDto, GesteDto, Guichet, InfoDto, LienCopiesDto,
    LienDto, LigneCopiesDto, LigneHseDto, LigneRegistreDto, MaDemande, MessageDto, MesuresDto,
    NatureGuichet, NatureReglageDto, NouveauLieuCopiesDto, NouveauMessageDto, OptionsCopiesDto,
    PreteDto, ProblemeCopiesDto, RaccourciGuichet, ReceptionnaireCopiesDto, ReglageNatureDto,
    ReglageRegistreDto, ReglageSiteCopiesDto, ReglagesDemandesDto, RegleDto,
    ResultatDecisionHseDto, ServiceDto, TransfertCopiesDto, ValeurDepot, ValidationCopiesDto,
};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/demandes", post(deposer))
        .route("/demandes/guichet", get(guichet))
        .route("/demandes/mes", get(mes_demandes))
        .route("/demandes/file", get(ma_file))
        .route("/demandes/hse", post(deposer_hse))
        .route("/demandes/hse/mes", get(mes_hse))
        .route("/demandes/hse/a-decider", get(hse_a_decider))
        .route("/demandes/hse/enveloppe", get(enveloppe_hse))
        .route("/demandes/hse/{id}/confirmer", post(confirmer_hse))
        .route("/demandes/hse/{id}/decider", post(decider_hse))
        .route("/demandes/copies/file", get(file_copies))
        .route("/demandes/copies", post(deposer_copies))
        .route(
            "/demandes/copies/fichiers",
            post(deposer_fichier_copies).layer(DefaultBodyLimit::max(
                ent_db::upload::PolitiqueFichiers::depuis_env()
                    .limite_corps_base64(ent_db::upload::UsageFichier::Document),
            )),
        )
        .route(
            "/demandes/copies/fichiers/{id}",
            axum::routing::delete(supprimer_fichier_copies),
        )
        .route("/demandes/copies/options", get(options_copies))
        .route("/demandes/copies/agents", get(agents_copies))
        .route("/demandes/copies/compteurs", get(compteurs_copies))
        .route("/demandes/copies/sites/{site}", put(regler_site_copies))
        .route(
            "/demandes/copies/sites/{site}/lieux",
            post(ajouter_lieu_copies),
        )
        .route(
            "/demandes/copies/sites/{site}/receptionnaires",
            put(designer_receptionnaire),
        )
        .route("/demandes/copies/{id}", get(detail_copies))
        .route(
            "/demandes/copies/{id}/fichiers/{fichier}/lien",
            post(lien_copies),
        )
        .route("/demandes/copies/{id}/retiree", post(retiree_copies))
        .route("/demandes/copies/{id}/annuler", post(annuler_copies))
        .route("/demandes/copies/{id}/probleme", post(probleme_copies))
        .route("/demandes/copies/{id}/transferer", post(transferer_copies))
        .route("/demandes/copies/mes", get(mes_copies))
        .route("/demandes/copies/a-valider", get(copies_a_valider))
        .route("/demandes/copies/{id}/valider", post(valider_copies))
        .route("/demandes/copies/{id}/impression", post(impression_copies))
        .route("/demandes/copies/{id}/prete", post(prete_copies))
        .route("/demandes/registre-sst", get(registre_sst))
        .route("/demandes/reglages", get(reglages))
        .route("/demandes/reglages/registre", put(regler_registre))
        .route(
            "/demandes/reglages/registre/effet/{mois}",
            get(effet_conservation),
        )
        .route("/demandes/{id}/mesures", put(noter_mesures))
        .route("/demandes/reglages/natures/{code}", put(regler_nature))
        .route("/demandes/reglages/services", post(creer_service))
        .route(
            "/demandes/reglages/services/{id}/membres",
            post(ajouter_membre),
        )
        .route(
            "/demandes/reglages/regles/{id}/retirer",
            post(retirer_regle),
        )
        .route("/demandes/{id}", get(detail))
        .route("/demandes/{id}/dossier", get(dossier))
        .route(
            "/demandes/{id}/messages",
            post(ecrire).layer(DefaultBodyLimit::max(CORPS_MAX)),
        )
        .route(
            "/demandes/{id}/cloturer",
            post(cloturer).layer(DefaultBodyLimit::max(CORPS_MAX)),
        )
        .route("/demandes/{id}/relacher", post(relacher))
        .route("/demandes/{id}/fichiers/{fichier}/lien", get(lien_fichier))
        .route("/demandes/{id}/prendre", post(prendre))
        .route("/demandes/{id}/annuler", post(annuler))
}

type Echec = (StatusCode, String);

/// Phrase fixe et code HTTP du refus : rien d'autre ne sort (NJ-93).
fn echec(e: RefusDemande) -> Echec {
    (
        StatusCode::from_u16(e.statut_http()).unwrap_or(StatusCode::SERVICE_UNAVAILABLE),
        e.message_public().to_string(),
    )
}

fn etat(e: EtatDemande) -> EtatDemandeDto {
    EtatDemandeDto {
        id: e.id,
        numero: e.numero,
        statut: e.statut,
        version: e.version,
    }
}

fn ma_demande(d: DemandeDemandeur) -> MaDemande {
    MaDemande {
        id: d.id,
        numero: d.numero,
        nature_code: d.nature_code,
        statut: d.statut,
        issue: d.issue,
        objet: d.objet,
        depose_le: d.depose_le,
        clos_le: d.clos_le,
        version: d.version,
    }
}

fn demande_file(d: DemandeTraitant) -> DemandeFile {
    DemandeFile {
        id: d.id,
        numero: d.numero,
        nature_code: d.nature_code,
        statut: d.statut,
        confidentialite: d.confidentialite,
        urgence: d.urgence,
        objet: d.objet,
        depose_le: d.depose_le,
        prise: d.attribuee_a_agent_id.is_some(),
        version: d.version,
    }
}

fn valeur(v: ValeurDepot) -> Valeur {
    match v {
        ValeurDepot::Texte(t) => Valeur::Texte(t),
        ValeurDepot::Entier(n) => Valeur::Entier(n),
        ValeurDepot::Decimal(d) => Valeur::Decimal(d),
        ValeurDepot::Date(d) => Valeur::Date(d),
        ValeurDepot::Heure(h) => Valeur::Heure(h),
        ValeurDepot::Bool(b) => Valeur::Bool(b),
        ValeurDepot::Code(c) => Valeur::Code(c),
        ValeurDepot::Ref(r) => Valeur::Ref(r),
    }
}

fn champ(c: ChampDepot) -> ValeurSaisie {
    ValeurSaisie {
        champ: c.champ,
        rang: c.rang,
        valeur: valeur(c.valeur),
    }
}

/// Formulaire dédié d'une nature : le guichet y renvoie au lieu du formulaire générique.
fn formulaire_de(code: &str) -> Option<String> {
    match code {
        "rh.hse" => Some("/web/demandes/hse".into()),
        "reprographie.tirage" => Some("/web/demandes/copies".into()),
        _ => None,
    }
}

async fn guichet(State(s): State<AppState>, session: EntSession) -> Result<Json<Guichet>, Echec> {
    let c = s
        .ent
        .catalogue_for_actor(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(echec)?;
    Ok(Json(Guichet {
        natures: c
            .natures
            .into_iter()
            .map(|n| NatureGuichet {
                formulaire: formulaire_de(n.code),
                code: n.code.to_string(),
                libelle: n.libelle.to_string(),
                mots_cles: n.mots_cles.iter().map(|m| (*m).to_string()).collect(),
                eleve_requis: n.eleve_requis,
                role_traitant: n.role_traitant,
                message_accueil: n.message_accueil.or_else(|| {
                    (n.code == ent_db::demandes_service::NATURE_RSST)
                        .then(|| AVERTISSEMENT_REGISTRE.to_string())
                }),
                delai_traitement_jours: n.delai_traitement_jours,
                champs_obligatoires: n.champs_obligatoires,
                champs: champs_de(n.code),
            })
            .collect(),
        raccourcis: c
            .raccourcis
            .into_iter()
            .map(|r| RaccourciGuichet {
                code: r.code.to_string(),
                libelle: r.libelle.to_string(),
                lien: r.lien.to_string(),
            })
            .collect(),
        signalement_grave: c.signalement_grave.to_string(),
        numeros_urgence: c.numeros_urgence.iter().map(|n| (*n).to_string()).collect(),
    }))
}

async fn deposer(
    State(s): State<AppState>,
    session: EntSession,
    Json(d): Json<DepotDemandeDto>,
) -> Result<(StatusCode, Json<EtatDemandeDto>), Echec> {
    // Le demandeur est la personne de la session : le corps n'a aucun champ d'identité (NJ-84).
    let depot = DepotDemande {
        nature_code: d.nature_code,
        objet: d.objet,
        texte: d.texte,
        valeurs: d.valeurs.into_iter().map(champ).collect(),
        urgence: None,
        eleve_id: d.eleve_id,
        pour_le_compte_de: None,
        canal: None,
        volet: None,
    };
    let sources = s
        .ent
        .sources_demandes_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            Some(&depot),
        )
        .await
        .map_err(echec)?;
    let e = s
        .ent
        .deposer_demande_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &sources,
            depot,
        )
        .await
        .map_err(echec)?;
    Ok((StatusCode::CREATED, Json(etat(e))))
}

async fn mes_demandes(
    State(s): State<AppState>,
    session: EntSession,
) -> Result<Json<Vec<MaDemande>>, Echec> {
    let l = s
        .ent
        .mes_demandes_for_actor(session.etablissement_id, session.user_id)
        .await
        .map_err(echec)?;
    Ok(Json(l.into_iter().map(ma_demande).collect()))
}

async fn ma_file(
    State(s): State<AppState>,
    session: EntSession,
) -> Result<Json<Vec<DemandeFile>>, Echec> {
    let sources = s
        .ent
        .sources_demandes_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            None,
        )
        .await
        .map_err(echec)?;
    let l = s
        .ent
        .ma_file_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &sources,
        )
        .await
        .map_err(echec)?;
    Ok(Json(l.into_iter().map(demande_file).collect()))
}

async fn detail(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Result<Json<MaDemande>, Echec> {
    let d = s
        .ent
        .demande_demandeur_for_actor(session.etablissement_id, session.user_id, id)
        .await
        .map_err(echec)?;
    Ok(Json(ma_demande(d)))
}

async fn geste(
    s: &AppState,
    session: &EntSession,
    id: Uuid,
    v: i32,
    g: Geste,
) -> Result<Json<EtatDemandeDto>, Echec> {
    let sources = s
        .ent
        .sources_demandes_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            None,
        )
        .await
        .map_err(echec)?;
    let e = s
        .ent
        .agir_sur_demande_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &sources,
            id,
            v,
            g,
        )
        .await
        .map_err(echec)?;
    Ok(Json(etat(e)))
}

async fn prendre(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(g): Json<GesteDto>,
) -> Result<Json<EtatDemandeDto>, Echec> {
    geste(&s, &session, id, g.version, Geste::Prendre).await
}

async fn annuler(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(g): Json<GesteDto>,
) -> Result<Json<EtatDemandeDto>, Echec> {
    geste(&s, &session, id, g.version, Geste::Annuler).await
}

// ───────────────────────── HSE ─────────────────────────

fn ligne_hse(l: LigneHse) -> LigneHseDto {
    LigneHseDto {
        demande_id: l.demande_id,
        numero: l.numero,
        statut: l.statut,
        motif: l.motif,
        volume_demande_quarts: l.volume_demande_quarts,
        volume_accorde_quarts: l.volume_accorde_quarts,
        fait_quarts: l.fait_quarts,
        transmis_quarts: l.transmis_quarts,
        decision: l.decision,
        periode_au: l.periode_au,
    }
}

async fn deposer_hse(
    State(s): State<AppState>,
    session: EntSession,
    Json(d): Json<DepotHseDto>,
) -> Result<(StatusCode, Json<EtatDemandeDto>), Echec> {
    let depot = DepotHse {
        motif: d.motif,
        objet: d.objet,
        precisions: d.precisions,
        volume_quarts: d.volume_quarts,
        periode_du: d.periode_du,
        periode_au: d.periode_au,
        lieu: d.lieu,
        classes: d.classes,
        groupes: vec![],
        seances: d
            .seances
            .into_iter()
            .map(|x| SeanceSaisie {
                jour: x.jour,
                debut: x.debut,
                duree_quarts: x.duree_quarts,
                fait: x.fait,
                lieu: None,
            })
            .collect(),
        pour_le_compte_de: d.pour_le_compte_de,
    };
    let routage = depot.vers_depot_demande().map_err(echec)?;
    let sources = s
        .ent
        .sources_demandes_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            Some(&routage),
        )
        .await
        .map_err(echec)?;
    let e = s
        .ent
        .deposer_hse_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &sources,
            depot,
        )
        .await
        .map_err(echec)?;
    Ok((StatusCode::CREATED, Json(etat(e))))
}

async fn mes_hse(
    State(s): State<AppState>,
    session: EntSession,
) -> Result<Json<Vec<LigneHseDto>>, Echec> {
    let l = s
        .ent
        .mes_hse_for_actor(session.etablissement_id, session.user_id)
        .await
        .map_err(echec)?;
    Ok(Json(l.into_iter().map(ligne_hse).collect()))
}

async fn hse_a_decider(
    State(s): State<AppState>,
    session: EntSession,
) -> Result<Json<Vec<LigneHseDto>>, Echec> {
    let sources = s
        .ent
        .sources_demandes_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            None,
        )
        .await
        .map_err(echec)?;
    let l = s
        .ent
        .hse_a_decider_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &sources,
        )
        .await
        .map_err(echec)?;
    Ok(Json(l.into_iter().map(ligne_hse).collect()))
}

async fn enveloppe_hse(
    State(s): State<AppState>,
    session: EntSession,
) -> Result<Json<EnveloppeHseDto>, Echec> {
    let e = s
        .ent
        .enveloppe_hse_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            None,
        )
        .await
        .map_err(echec)?;
    Ok(Json(EnveloppeHseDto {
        saisie: e.saisie,
        total_quarts: e.total_quarts,
        engage_quarts: e.engage_quarts,
        fait_quarts: e.fait_quarts,
        restant_quarts: e.restant_quarts,
    }))
}

async fn confirmer_hse(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, Echec> {
    let sources = s
        .ent
        .sources_demandes_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            None,
        )
        .await
        .map_err(echec)?;
    s.ent
        .confirmer_hse_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &sources,
            id,
        )
        .await
        .map_err(echec)?;
    Ok(Json(serde_json::json!({})))
}

async fn decider_hse(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<DecisionHseDto>,
) -> Result<Json<ResultatDecisionHseDto>, Echec> {
    let decision = match (d.decision.as_str(), d.volume_quarts, d.motif.clone()) {
        ("accordee", _, _) => DecisionHse::Accorder,
        ("accordee_partiellement", Some(v), Some(m)) => DecisionHse::AccorderEnPartie {
            volume_quarts: v,
            motif: m,
        },
        ("refusee", _, Some(m)) => DecisionHse::Refuser { motif: m },
        _ => return Err(echec(RefusDemande::Invalide("La décision est incomplète."))),
    };
    let sources = s
        .ent
        .sources_demandes_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            None,
        )
        .await
        .map_err(echec)?;
    let r = s
        .ent
        .decider_hse_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &sources,
            &HeuresAbsentes,
            id,
            d.version,
            decision,
            OptionsDecision {
                confirmer_depassement: d.confirmer_depassement,
                motif_depassement: d.motif_depassement,
            },
        )
        .await
        .map_err(echec)?;
    Ok(Json(ResultatDecisionHseDto {
        decision: r.decision,
        volume_accorde_quarts: r.volume_accorde_quarts,
        seances_transmises: r.seances_transmises,
        depassement_enveloppe: r.depassement_enveloppe,
    }))
}

// ───────────────────────── Reprographie ─────────────────────────

fn ligne_copies(l: LigneImpression) -> LigneCopiesDto {
    LigneCopiesDto {
        demande_id: l.demande_id,
        numero: l.numero,
        site_id: l.site_id,
        etat: l.etat,
        format: l.format,
        couleur: l.couleur,
        recto_verso: l.recto_verso,
        agrafage: l.agrafage,
        copies_total: l.copies_total,
        exemplaires_total: l.exemplaires_total,
        pour_le: l.pour_le,
        avertissement_delai: l.avertissement_delai,
        demandeur_nom: l.demandeur_nom,
        retrait_lieu: l.retrait_lieu,
    }
}

async fn file_copies(
    State(s): State<AppState>,
    session: EntSession,
) -> Result<Json<Vec<LigneCopiesDto>>, Echec> {
    let l = s
        .ent
        .file_impression_for_actor(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(echec)?;
    Ok(Json(l.into_iter().map(ligne_copies).collect()))
}

async fn mes_copies(
    State(s): State<AppState>,
    session: EntSession,
) -> Result<Json<Vec<LigneCopiesDto>>, Echec> {
    let l = s
        .ent
        .mes_repro_for_actor(session.etablissement_id, session.user_id)
        .await
        .map_err(echec)?;
    Ok(Json(l.into_iter().map(ligne_copies).collect()))
}

async fn copies_a_valider(
    State(s): State<AppState>,
    session: EntSession,
) -> Result<Json<Vec<LigneCopiesDto>>, Echec> {
    let l = s
        .ent
        .repro_a_valider_for_actor(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(echec)?;
    Ok(Json(l.into_iter().map(ligne_copies).collect()))
}

async fn valider_copies(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(v): Json<ValidationCopiesDto>,
) -> Result<Json<EtatDemandeDto>, Echec> {
    let e = s
        .ent
        .valider_repro_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            v.accepter,
            v.note.as_deref(),
        )
        .await
        .map_err(echec)?;
    Ok(Json(etat(e)))
}

async fn impression_copies(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Result<Json<EtatDemandeDto>, Echec> {
    let e = s
        .ent
        .mettre_en_impression_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map_err(echec)?;
    Ok(Json(etat(e)))
}

/// « Prête » : un geste de **session** (NJ-92). Il n'existe aucune route `GET` ni lien signé qui l'accomplisse.
async fn prete_copies(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(p): Json<PreteDto>,
) -> Result<Json<EtatDemandeDto>, Echec> {
    let e = s
        .ent
        .marquer_prete_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            p.lieu_retrait,
        )
        .await
        .map_err(echec)?;
    Ok(Json(etat(e)))
}

// ───────────────────────── Détail, réponses, réglages, registre ─────────────────────────

/// Quatre fichiers de 5 Mo, encodés.
const CORPS_MAX: usize = 28 * 1024 * 1024;

fn champs_de(code: &str) -> Vec<ChampGuichet> {
    let Some(n) = ent_db::demandes_catalogue::nature_declaree(code) else {
        return vec![];
    };
    n.champs
        .iter()
        .filter_map(|c| {
            let (genre, options) = match c.type_ {
                ChampType::Texte { .. } => ("texte", vec![]),
                ChampType::Entier { .. } => ("entier", vec![]),
                ChampType::Date => ("date", vec![]),
                ChampType::Heure => ("heure", vec![]),
                ChampType::Bool => ("oui_non", vec![]),
                ChampType::Liste(l) => ("liste", l.iter().map(|o| (*o).to_string()).collect()),
                // Références à un autre objet et montants : saisis par le service, jamais au guichet.
                ChampType::Ref | ChampType::Decimal => return None,
            };
            Some(ChampGuichet {
                code: c.code.to_string(),
                genre: genre.to_string(),
                obligatoire: c.obligatoire,
                options,
            })
        })
        .collect()
}

async fn sources(
    s: &AppState,
    session: EntSession,
) -> Result<ent_db::demandes_routage::SourcesFiles, Echec> {
    s.ent
        .sources_demandes_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            None,
        )
        .await
        .map_err(echec)
}

fn joints(f: Vec<FichierEnvoiDto>) -> Result<Vec<FichierJoint>, Echec> {
    use base64::Engine;
    f.into_iter()
        .map(|f| {
            let contenu = base64::engine::general_purpose::STANDARD
                .decode(f.contenu_base64.as_bytes())
                .map_err(|_| echec(RefusDemande::Invalide("Le fichier n'a pas pu être lu.")))?;
            Ok(FichierJoint {
                nom: f.nom,
                mime: f.mime,
                contenu,
            })
        })
        .collect()
}

fn fichier_dto(f: &FichierVu) -> FichierDto {
    FichierDto {
        id: f.id,
        mime: f.mime.clone(),
        taille: f.taille,
        le: f.le,
        interne: f.interne,
    }
}

fn texte_valeur(v: &Valeur) -> String {
    match v {
        Valeur::Texte(t) | Valeur::Code(t) | Valeur::Decimal(t) => t.clone(),
        Valeur::Entier(n) => n.to_string(),
        Valeur::Date(d) => d.format("%d/%m/%Y").to_string(),
        Valeur::Heure(h) => h.format("%H:%M").to_string(),
        Valeur::Bool(b) => (if *b { "Oui" } else { "Non" }).to_string(),
        Valeur::Ref(r) => r.to_string(),
    }
}

async fn dossier(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Result<Json<DossierDto>, Echec> {
    let (etab, user, role) = (
        session.etablissement_id,
        session.user_id,
        session.role.clone(),
    );
    let src = sources(&s, session.clone()).await?;
    let lien = s
        .ent
        .lien_demande_for_actor(etab, user, &role, &src, id)
        .await
        .map_err(echec)?;
    let service = lien == "traitant";
    struct Base {
        numero: String,
        nature_code: String,
        statut: String,
        issue: Option<String>,
        version: i32,
        objet: Option<String>,
        texte: Option<String>,
        depose_le: Option<chrono::DateTime<chrono::Utc>>,
        clos_le: Option<chrono::DateTime<chrono::Utc>>,
    }
    let mut demandeur = None;
    let mut attribuee = None;
    let base = if service {
        let d = s
            .ent
            .demande_traitant_for_actor(etab, user, &role, &src, RefDemande::Id(id))
            .await
            .map_err(echec)?;
        attribuee = d.attribuee_a_agent_id;
        if let Some(p) = d.demandeur_personne_id {
            demandeur = s
                .ent
                .noms_personnes(etab, &[p])
                .await
                .map_err(echec)?
                .remove(&p);
        }
        Base {
            numero: d.numero,
            nature_code: d.nature_code,
            statut: d.statut,
            issue: None,
            version: d.version,
            objet: d.objet,
            texte: d.texte,
            depose_le: d.depose_le,
            clos_le: d.clos_le,
        }
    } else {
        let d = s
            .ent
            .demande_demandeur_for_actor(etab, user, id)
            .await
            .map_err(echec)?;
        Base {
            numero: d.numero,
            nature_code: d.nature_code,
            statut: d.statut,
            issue: d.issue,
            version: d.version,
            objet: d.objet,
            texte: d.texte,
            depose_le: d.depose_le,
            clos_le: d.clos_le,
        }
    };
    let decl = ent_db::demandes_catalogue::nature_declaree(&base.nature_code);
    let infos = s
        .ent
        .valeurs_demande_for_actor(etab, user, &role, &src, id)
        .await
        .map_err(echec)?
        .into_iter()
        .map(|v| InfoDto {
            valeur: texte_valeur(&v.valeur),
            champ: v.champ,
        })
        .collect();
    let fichiers = s
        .ent
        .fichiers_demande_for_actor(etab, user, &role, &src, id)
        .await
        .map_err(echec)?;
    let messages = s
        .ent
        .messages_for_actor(etab, user, &role, &src, id)
        .await
        .map_err(echec)?
        .into_iter()
        .map(|m| MessageDto {
            fichiers: fichiers
                .iter()
                .filter(|f| f.message_id == Some(m.id))
                .map(fichier_dto)
                .collect(),
            id: m.id,
            le: m.le,
            auteur: m.auteur,
            du_service: m.du_service,
            interne: m.fil != "demandeur",
            texte: m.texte,
        })
        .collect();
    let etapes = s
        .ent
        .etapes_demande_for_actor(etab, user, &role, &src, id)
        .await
        .map_err(echec)?
        .into_iter()
        .map(|(etape, le)| EtapeDto { etape, le })
        .collect();
    let registre = base.nature_code == ent_db::demandes_service::NATURE_RSST;
    let mesures_registre = if registre {
        s.ent
            .mesures_registre_for_actor(etab, user, &role, &src, id)
            .await
            .map_err(echec)?
    } else {
        None
    };
    let finie = ent_db::demandes_service::est_terminee(&base.statut);
    let demandeur_seul = !service;
    // Une demande prise se relâche et se clôt par son porteur seul : l'écran ne propose pas un geste refusé.
    let tient = service
        && s.ent
            .tient_demande_for_actor(etab, user, attribuee)
            .await
            .map_err(echec)?;
    Ok(Json(DossierDto {
        id,
        nature: decl.map_or_else(|| base.nature_code.clone(), |n| n.libelle.to_string()),
        numero: base.numero,
        nature_code: base.nature_code,
        peut_prendre: service && !finie && attribuee.is_none(),
        peut_relacher: tient && !finie && attribuee.is_some(),
        peut_cloturer: tient && !finie,
        peut_annuler: demandeur_seul && base.statut == "deposee",
        peut_repondre: !finie,
        statut: base.statut,
        issue: base.issue,
        version: base.version,
        objet: base.objet,
        texte: base.texte,
        depose_le: base.depose_le,
        clos_le: base.clos_le,
        demandeur,
        infos,
        messages,
        fichiers: fichiers
            .iter()
            .filter(|f| f.message_id.is_none())
            .map(fichier_dto)
            .collect(),
        etapes,
        cote_service: service,
        mesures_registre,
        peut_noter_mesures: registre && service,
    }))
}

async fn ecrire(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<NouveauMessageDto>,
) -> Result<(StatusCode, Json<serde_json::Value>), Echec> {
    let src = sources(&s, session.clone()).await?;
    let fichiers = joints(m.fichiers)?;
    let mid = s
        .ent
        .repondre_demande_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &src,
            id,
            &m.texte,
            m.interne,
            fichiers,
        )
        .await
        .map_err(echec)?;
    Ok((StatusCode::CREATED, Json(serde_json::json!({ "id": mid }))))
}

async fn cloturer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ClotureDto>,
) -> Result<Json<EtatDemandeDto>, Echec> {
    let issue = Issue::parse(&c.issue)
        .ok_or_else(|| echec(RefusDemande::Invalide("Choisissez l'issue de la demande.")))?;
    let src = sources(&s, session.clone()).await?;
    let fichiers = joints(c.fichiers)?;
    let e = s
        .ent
        .cloturer_demande_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &src,
            id,
            c.version,
            issue,
            c.message,
            fichiers,
        )
        .await
        .map_err(echec)?;
    Ok(Json(etat(e)))
}

async fn relacher(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(g): Json<GesteDto>,
) -> Result<Json<EtatDemandeDto>, Echec> {
    geste(&s, &session, id, g.version, Geste::Relacher).await
}

async fn lien_fichier(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, fichier)): Path<(Uuid, Uuid)>,
) -> Result<Json<LienDto>, Echec> {
    let src = sources(&s, session.clone()).await?;
    let url = s
        .ent
        .lien_fichier_demande_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &src,
            id,
            fichier,
        )
        .await
        .map_err(echec)?;
    Ok(Json(LienDto { url }))
}

async fn registre_sst(
    State(s): State<AppState>,
    session: EntSession,
) -> Result<Json<Vec<LigneRegistreDto>>, Echec> {
    let l = s
        .ent
        .registre_sst_for_actor(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(echec)?;
    Ok(Json(
        l.into_iter()
            .map(|l| LigneRegistreDto {
                id: l.id,
                numero: l.numero,
                statut: l.statut,
                agent: l.agent,
                depose_le: l.depose_le,
                date_constat: l.date_constat,
                lieu: l.lieu,
                observations: l.observations,
                suggestions: l.suggestions,
                mesures: l.mesures,
                clos_le: l.clos_le,
            })
            .collect(),
    ))
}

/// Une règle de membres en clair.
fn libelle_regle(source: &str, code: Option<&str>, personne: Option<&str>) -> String {
    if let Some(p) = personne {
        return p.to_string();
    }
    let code = code.unwrap_or_default().replace('_', " ");
    match source {
        "mission" => format!("Mission « {code} »"),
        _ => format!("Fonction « {code} »"),
    }
}

async fn reglages(
    State(s): State<AppState>,
    session: EntSession,
) -> Result<Json<ReglagesDemandesDto>, Echec> {
    let r = s
        .ent
        .reglages_demandes_for_actor(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(echec)?;
    let (nom_visible, conservation_mois) = s
        .ent
        .reglage_registre_for_actor(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(echec)?;
    let registre = ReglageRegistreDto {
        nom_visible,
        conservation_mois,
        effacement_confirme: false,
    };
    Ok(Json(ReglagesDemandesDto {
        natures: r
            .natures
            .into_iter()
            .map(|n| NatureReglageDto {
                code: n.code.to_string(),
                libelle: n.libelle.to_string(),
                publics_possibles: n
                    .publics_possibles
                    .iter()
                    .map(|p| (*p).to_string())
                    .collect(),
                actif: n.actif,
                publics: n.publics,
                file_code: n.file_code,
            })
            .collect(),
        services: r
            .services
            .into_iter()
            .map(|f| ServiceDto {
                id: f.id,
                code: f.code,
                libelle: f.libelle,
                membres: f.membres,
                regles: f
                    .regles
                    .into_iter()
                    .map(|x| RegleDto {
                        libelle: libelle_regle(&x.source, x.code.as_deref(), x.personne.as_deref()),
                        id: x.id,
                        responsable: x.responsable,
                    })
                    .collect(),
            })
            .collect(),
        agents: r
            .agents
            .into_iter()
            .map(|(id, nom)| AgentChoixDto { id, nom })
            .collect(),
        registre,
    }))
}

async fn regler_nature(
    State(s): State<AppState>,
    session: EntSession,
    Path(code): Path<String>,
    Json(r): Json<ReglageNatureDto>,
) -> Result<StatusCode, Echec> {
    let publics = r
        .publics
        .iter()
        .map(|p| {
            ent_db::demandes_routage::parse_public(p)
                .ok_or_else(|| echec(RefusDemande::Invalide("Ce public n'existe pas.")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    // Les délais et le texte d'aide ne sont pas sur cet écran : ils restent tels que réglés.
    let (delai_prise_jours, delai_traitement_jours, texte_aide) = s
        .ent
        .precisions_nature_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &code,
        )
        .await
        .map_err(echec)?;
    let reglage = ent_db::demandes_routage::ReglageNature {
        actif: r.actif,
        publics,
        delai_prise_jours,
        delai_traitement_jours,
        file_defaut_code: Some(r.file_code).filter(|f| !f.is_empty()),
        texte_aide,
    };
    s.ent
        .regler_nature_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &code,
            reglage,
        )
        .await
        .map_err(echec)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn creer_service(
    State(s): State<AppState>,
    session: EntSession,
    Json(c): Json<CreationServiceDto>,
) -> Result<StatusCode, Echec> {
    let (etab, user) = (session.etablissement_id, session.user_id);
    let files = s
        .ent
        .files_for_actor(etab, user, &session.role)
        .await
        .map_err(echec)?;
    let repli = files.iter().find(|f| f.code == "tri").map(|f| f.id);
    // Code technique dérivé d'un identifiant : le libellé peut contenir des accents et des espaces.
    let code = format!("service_{}", &Uuid::new_v4().simple().to_string()[..12]);
    let n = ent_db::demandes_files::NouvelleFile {
        code,
        libelle: c.libelle,
        role_traitant: None,
        type_: ent_db::demandes_files::TypeFile::Service,
        site_id: None,
        service_calendrier: None,
        delai_vise_jours: None,
        message_accueil: None,
        repli_id: repli,
    };
    s.ent
        .creer_file_for_actor(etab, user, &session.role, n)
        .await
        .map_err(echec)?;
    Ok(StatusCode::CREATED)
}

async fn ajouter_membre(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<AjoutMembreDto>,
) -> Result<StatusCode, Echec> {
    let saisie = ent_db::demandes_files::RegleMembreSaisie {
        source: ent_db::demandes_files::SourceMembre::Agent {
            agent_id: m.agent_id,
        },
        responsable: m.responsable,
        rang: 1,
        du: None,
        au: None,
    };
    s.ent
        .ajouter_regle_membre_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            saisie,
            false,
        )
        .await
        .map_err(echec)?;
    Ok(StatusCode::CREATED)
}

async fn retirer_regle(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, Echec> {
    s.ent
        .retirer_regle_membre_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map_err(echec)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Affiché avant le dépôt d'une fiche : elle est lue par tout le personnel.
const AVERTISSEMENT_REGISTRE: &str = "La fiche est lue par tout le personnel : n'y écrivez aucune information médicale ni le nom d'un élève ou d'un collègue.";

async fn noter_mesures(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<MesuresDto>,
) -> Result<StatusCode, Echec> {
    let src = sources(&s, session.clone()).await?;
    s.ent
        .noter_mesures_registre_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &src,
            id,
            &c.texte,
        )
        .await
        .map_err(echec)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn regler_registre(
    State(s): State<AppState>,
    session: EntSession,
    Json(c): Json<ReglageRegistreDto>,
) -> Result<StatusCode, Echec> {
    s.ent
        .regler_registre_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            c.nom_visible,
            c.conservation_mois,
            c.effacement_confirme,
        )
        .await
        .map_err(echec)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn effet_conservation(
    State(s): State<AppState>,
    session: EntSession,
    Path(mois): Path<u32>,
) -> Result<Json<EffetConservationDto>, Echec> {
    let fiches = s
        .ent
        .effet_conservation_registre_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            mois,
        )
        .await
        .map_err(echec)?;
    Ok(Json(EffetConservationDto { fiches }))
}

// ───────────────────────── Copies : demander, suivre, régler (socle 44, RM5) ─────────────────────────

fn octets_de(contenu: &str) -> Result<Vec<u8>, Echec> {
    base64::Engine::decode(&base64::engine::general_purpose::STANDARD, contenu.trim())
        .map_err(|_| (StatusCode::BAD_REQUEST, "Fichier illisible.".to_string()))
}

async fn deposer_fichier_copies(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<FichierCopiesEnvoiDto>,
) -> Result<(StatusCode, Json<FichierCopiesDto>), Echec> {
    let octets = octets_de(&b.contenu_base64)?;
    let f = s
        .ent
        .deposer_fichier_repro_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &b.nom,
            &octets,
        )
        .await
        .map_err(echec)?;
    Ok((StatusCode::CREATED, Json(f)))
}

async fn supprimer_fichier_copies(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, Echec> {
    s.ent
        .supprimer_fichier_repro_for_actor(session.etablissement_id, session.user_id, id)
        .await
        .map_err(echec)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn options_copies(
    State(s): State<AppState>,
    session: EntSession,
) -> Result<Json<OptionsCopiesDto>, Echec> {
    let o = s
        .ent
        .options_repro_for_actor(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(echec)?;
    Ok(Json(o))
}

async fn agents_copies(
    State(s): State<AppState>,
    session: EntSession,
) -> Result<Json<Vec<AgentCopiesDto>>, Echec> {
    let l = s
        .ent
        .agents_repro_for_actor(session.etablissement_id, session.user_id, &session.role)
        .await
        .map_err(echec)?;
    Ok(Json(l))
}

async fn deposer_copies(
    State(s): State<AppState>,
    session: EntSession,
    Json(d): Json<DepotCopiesDto>,
) -> Result<(StatusCode, Json<DepotCopiesResultatDto>), Echec> {
    let depot = DepotRepro {
        site_id: d.site_id,
        objet: d.objet,
        motif: None,
        documents: d.fichiers,
        format: d.format,
        couleur: d.couleur,
        recto_verso: d.recto_verso,
        agrafage: d.agrafage,
        cibles: d
            .cibles
            .into_iter()
            .map(|c| CibleRepro {
                classe_id: c.classe_id,
                groupe_id: c.groupe_id,
                exemplaires: c.exemplaires,
                retrait_lieu_id: None,
            })
            .collect(),
        exemplaires: d.exemplaires,
        pour_le: d.pour_le,
        pour_heure: None,
        retrait_lieu_id: d.retrait_lieu_id,
        oeuvres: d
            .oeuvres
            .into_iter()
            .map(|o| OeuvreSaisie {
                genre: o.genre,
                titre: o.titre,
                auteur: None,
                editeur: None,
                pages_copiees: o.pages_copiees,
                pages_oeuvre: o.pages_oeuvre,
            })
            .collect(),
        pour_le_compte_de: None,
        finitions: FinitionsRepro {
            perforation: d.finitions.perforation,
            plastification: d.finitions.plastification,
            reliure: d.finitions.reliure,
        },
        consigne: d.consigne,
    };
    let sources = s
        .ent
        .sources_demandes_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            Some(&depot.pour_routage()),
        )
        .await
        .map_err(echec)?;
    let port = s
        .ent
        .port_repro_fichiers(session.etablissement_id, &depot.documents)
        .await
        .map_err(echec)?;
    let r = s
        .ent
        .deposer_repro_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &sources,
            &port,
            depot,
        )
        .await
        .map_err(echec)?;
    Ok((
        StatusCode::CREATED,
        Json(DepotCopiesResultatDto {
            id: r.etat.id,
            numero: r.etat.numero,
            etat: r.etat_repro,
            copies_total: r.copies_total,
            validation_requise: r.validation_requise,
            avertissement_delai: r.avertissement_delai,
            avertissement_cfc: r.avertissement_cfc,
        }),
    ))
}

async fn detail_copies(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Result<Json<DetailCopiesDto>, Echec> {
    let d = s
        .ent
        .detail_copies_for_actor(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map_err(echec)?;
    Ok(Json(d))
}

async fn lien_copies(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, fichier)): Path<(Uuid, Uuid)>,
) -> Result<Json<LienCopiesDto>, Echec> {
    let url = s
        .ent
        .lien_fichier_repro_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            fichier,
        )
        .await
        .map_err(echec)?;
    Ok(Json(LienCopiesDto { url }))
}

async fn retiree_copies(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, Echec> {
    s.ent
        .marquer_retiree_for_actor(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map_err(echec)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn annuler_copies(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Result<Json<EtatDemandeDto>, Echec> {
    let e = s
        .ent
        .annuler_repro_for_actor(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map_err(echec)?;
    Ok(Json(etat(e)))
}

async fn probleme_copies(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ProblemeCopiesDto>,
) -> Result<Json<EtatDemandeDto>, Echec> {
    let e = s
        .ent
        .signaler_probleme_repro_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &b.probleme,
        )
        .await
        .map_err(echec)?;
    Ok(Json(etat(e)))
}

async fn transferer_copies(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TransfertCopiesDto>,
) -> Result<StatusCode, Echec> {
    s.ent
        .transferer_repro_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            b.site_id,
        )
        .await
        .map_err(echec)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn regler_site_copies(
    State(s): State<AppState>,
    session: EntSession,
    Path(site): Path<Uuid>,
    Json(b): Json<ReglageSiteCopiesDto>,
) -> Result<StatusCode, Echec> {
    let r = ReglageSiteRepro {
        site_id: site,
        seuil_copies: b.seuil_copies,
        delai_jours: b.delai_jours,
        couleur_a_valider: b.couleur_a_valider,
        perforation: b.perforation,
        plastification: b.plastification,
        reliure: b.reliure,
        a3: b.a3,
        rappel_retrait_jours: b.rappel_retrait_jours,
        conservation_jours: b.conservation_jours,
    };
    s.ent
        .regler_site_repro_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            site,
            r,
        )
        .await
        .map_err(echec)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn ajouter_lieu_copies(
    State(s): State<AppState>,
    session: EntSession,
    Path(site): Path<Uuid>,
    Json(b): Json<NouveauLieuCopiesDto>,
) -> Result<StatusCode, Echec> {
    s.ent
        .ajouter_lieu_retrait_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            site,
            &b.libelle,
        )
        .await
        .map_err(echec)?;
    Ok(StatusCode::CREATED)
}

async fn designer_receptionnaire(
    State(s): State<AppState>,
    session: EntSession,
    Path(site): Path<Uuid>,
    Json(b): Json<ReceptionnaireCopiesDto>,
) -> Result<StatusCode, Echec> {
    s.ent
        .designer_receptionnaire_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            site,
            b.agent_id,
            b.designer,
        )
        .await
        .map_err(echec)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(serde::Deserialize)]
struct MoisQuery {
    mois: chrono::NaiveDate,
}

async fn compteurs_copies(
    State(s): State<AppState>,
    session: EntSession,
    axum::extract::Query(q): axum::extract::Query<MoisQuery>,
) -> Result<Json<CompteursCopiesDto>, Echec> {
    let (lignes, csv) = s
        .ent
        .compteurs_repro_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            q.mois,
        )
        .await
        .map_err(echec)?;
    Ok(Json(CompteursCopiesDto {
        lignes: lignes
            .into_iter()
            .map(|l| CompteurCopiesDto {
                site_id: l.site_id,
                demandeur_nom: l.demandeur_nom,
                couleur: l.couleur,
                demandes: l.demandes,
                copies: l.copies,
            })
            .collect(),
        csv,
    }))
}
