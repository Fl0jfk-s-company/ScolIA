//! Routes `/comptabilite/achats/*` et `/comptabilite/fournisseurs/*` du socle 48, lots CG5 à CG7a : fournisseurs, demandes, commandes,
//! réceptions, factures fournisseurs, lots de paiement.
//!
//! Aucune règle ici : droits (`fournisseurs.*`, `achats.*`, `factures_fournisseurs.*`, `paiements_fournisseurs.*`, D-017), séparation
//! des tâches, seuils, rapprochement et cloisonnement par établissement sont dans `ent-db`. Types JSON :
//! `ent_types::comptabilite_achats`. Montants en centimes ; jamais d'IBAN en clair dans une réponse (R-CG47).

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use ent_types::comptabilite_achats::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/comptabilite/achats/parametres",
            get(parametres).put(modifier_parametres),
        )
        .route(
            "/comptabilite/achats/categories",
            get(categories).post(creer_categorie),
        )
        .route(
            "/comptabilite/achats/categories/initialiser",
            post(initialiser_categories),
        )
        .route(
            "/comptabilite/achats/categories/{id}/desactiver",
            post(desactiver_categorie),
        )
        .route(
            "/comptabilite/fournisseurs",
            get(fournisseurs).post(creer_fournisseur),
        )
        .route("/comptabilite/fournisseurs/choix", get(fournisseurs_choix))
        .route("/comptabilite/fournisseurs/doublons", get(doublons))
        .route(
            "/comptabilite/fournisseurs/vigilances",
            get(vigilances_a_echoir),
        )
        .route(
            "/comptabilite/fournisseurs/iban/{banque}/contre-appel",
            post(contre_appel),
        )
        .route(
            "/comptabilite/fournisseurs/iban/{banque}/valider",
            post(valider_iban),
        )
        .route(
            "/comptabilite/fournisseurs/iban/{banque}/refuser",
            post(refuser_iban),
        )
        .route(
            "/comptabilite/fournisseurs/{id}",
            get(fournisseur).put(modifier_fournisseur),
        )
        .route("/comptabilite/fournisseurs/{id}/bloquer", post(bloquer))
        .route("/comptabilite/fournisseurs/{id}/debloquer", post(debloquer))
        .route("/comptabilite/fournisseurs/{id}/archiver", post(archiver))
        .route(
            "/comptabilite/fournisseurs/{id}/contacts",
            post(ajouter_contact),
        )
        .route(
            "/comptabilite/fournisseurs/{id}/contacts/{contact}/retirer",
            post(retirer_contact),
        )
        .route(
            "/comptabilite/fournisseurs/{id}/vigilances",
            post(saisir_vigilance),
        )
        .route("/comptabilite/fournisseurs/{id}/iban", post(proposer_iban))
        .route(
            "/comptabilite/achats/catalogue",
            get(catalogue).post(creer_article),
        )
        .route(
            "/comptabilite/achats/catalogue/{id}",
            axum::routing::put(modifier_article),
        )
        .route(
            "/comptabilite/achats/demandes",
            get(demandes).post(creer_demande),
        )
        .route(
            "/comptabilite/achats/demandes/{id}",
            get(demande).put(modifier_demande),
        )
        .route(
            "/comptabilite/achats/demandes/{id}/devis",
            post(ajouter_devis),
        )
        .route(
            "/comptabilite/achats/demandes/{id}/devis/{devis}/retirer",
            post(retirer_devis),
        )
        .route(
            "/comptabilite/achats/demandes/{id}/soumettre",
            post(soumettre_demande),
        )
        .route(
            "/comptabilite/achats/demandes/{id}/valider",
            post(valider_demande),
        )
        .route(
            "/comptabilite/achats/demandes/{id}/refuser",
            post(refuser_demande),
        )
        .route(
            "/comptabilite/achats/demandes/{id}/renvoyer",
            post(renvoyer_demande),
        )
        .route(
            "/comptabilite/achats/demandes/{id}/annuler",
            post(annuler_demande),
        )
        .route(
            "/comptabilite/achats/commandes",
            get(commandes).post(creer_commande),
        )
        .route("/comptabilite/achats/commandes/reliquats", get(reliquats))
        .route("/comptabilite/achats/commandes/{id}", get(commande))
        .route(
            "/comptabilite/achats/commandes/{id}/envoyer",
            post(envoyer_commande),
        )
        .route(
            "/comptabilite/achats/commandes/{id}/annuler",
            post(annuler_commande),
        )
        .route(
            "/comptabilite/achats/commandes/{id}/solder",
            post(solder_commande),
        )
        .route(
            "/comptabilite/achats/commandes/{id}/engagement",
            post(ajuster_engagement),
        )
        .route(
            "/comptabilite/achats/commandes/{id}/receptions",
            post(enregistrer_reception),
        )
        .route(
            "/comptabilite/achats/receptions/suivi",
            get(suivi_receptions),
        )
        .route(
            "/comptabilite/achats/receptions/reglages",
            axum::routing::put(regler_receptions),
        )
        .route("/comptabilite/achats/colis", post(recevoir_colis))
        .route(
            "/comptabilite/achats/colis/{id}/traiter",
            post(traiter_colis),
        )
        .route(
            "/comptabilite/achats/denrees",
            get(denrees).post(creer_denree),
        )
        .route("/comptabilite/achats/denrees/{id}/prix", post(prix_denree))
        .route(
            "/comptabilite/achats/denrees/commande",
            post(commander_denrees),
        )
        .route(
            "/comptabilite/achats/factures",
            get(factures).post(deposer_facture),
        )
        .route("/comptabilite/achats/factures/{id}", get(facture))
        .route(
            "/comptabilite/achats/factures/{id}/rapprocher",
            post(rapprocher_facture),
        )
        .route(
            "/comptabilite/achats/factures/{id}/accepter-ecart",
            post(accepter_ecart),
        )
        .route(
            "/comptabilite/achats/factures/{id}/debloquer",
            post(debloquer_facture),
        )
        .route(
            "/comptabilite/achats/factures/{id}/bon-a-payer",
            post(bon_a_payer),
        )
        .route(
            "/comptabilite/achats/factures/{id}/annuler",
            post(annuler_facture),
        )
        .route(
            "/comptabilite/achats/factures/{id}/litige",
            post(ouvrir_litige),
        )
        .route(
            "/comptabilite/achats/factures/{id}/litige/echanges",
            post(echange_litige),
        )
        .route(
            "/comptabilite/achats/factures/{id}/litige/clore",
            post(clore_litige),
        )
        .route(
            "/comptabilite/fournisseurs/{id}/fusionner",
            post(fusionner_fournisseur),
        )
        .route("/comptabilite/fournisseurs/fusions", get(fusions))
        .route(
            "/comptabilite/fournisseurs/fusions/{fusion}/confirmer",
            post(confirmer_fusion),
        )
        .route(
            "/comptabilite/fournisseurs/fusions/{fusion}/refuser",
            post(refuser_fusion),
        )
        .route(
            "/comptabilite/fournisseurs/fusions/{fusion}/annuler",
            post(annuler_fusion),
        )
        .route(
            "/comptabilite/achats/emetteur",
            get(emetteur).post(definir_emetteur),
        )
        .route("/comptabilite/achats/paiements/a-payer", get(a_payer))
        .route("/comptabilite/achats/lots", get(lots).post(preparer_lot))
        .route("/comptabilite/achats/lots/{id}", get(lot))
        .route(
            "/comptabilite/achats/lots/{id}/soumettre",
            post(soumettre_lot),
        )
        .route("/comptabilite/achats/lots/{id}/valider", post(valider_lot))
        .route("/comptabilite/achats/lots/{id}/fichier", post(fichier_lot))
        .route(
            "/comptabilite/achats/lots/{id}/remettre",
            post(remettre_lot),
        )
        .route("/comptabilite/achats/lots/{id}/annuler", post(annuler_lot))
        .route(
            "/comptabilite/achats/contrats",
            get(contrats).post(creer_contrat),
        )
        .route(
            "/comptabilite/achats/contrats/a-echoir",
            get(contrats_a_echoir),
        )
        .route("/comptabilite/achats/contrats/{id}", get(contrat))
        .route(
            "/comptabilite/achats/contrats/{id}/resilier",
            post(resilier_contrat),
        )
        .route(
            "/comptabilite/achats/contrats/{id}/echeances/{echeance}/commander",
            post(commander_echeance),
        )
}

#[derive(Deserialize)]
struct HorizonVigilance {
    #[serde(default = "horizon_defaut")]
    jours: i64,
}

fn horizon_defaut() -> i64 {
    30
}

// ── Réglages et catégories ──────────────────────────────────────────────────────────────────────────────────────

async fn parametres(State(st): State<AppState>, s: EntSession) -> Res<Json<AchatParametreDto>> {
    Ok(Json(
        st.ent
            .cg_achat_parametre_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn modifier_parametres(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ModifierAchatParametreBody>,
) -> Res<Json<AchatParametreDto>> {
    Ok(Json(
        st.ent
            .cg_achat_parametre_modifier_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn categories(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<CategorieAchatDto>>> {
    Ok(Json(
        st.ent
            .cg_categories_achat_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn creer_categorie(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreerCategorieAchatBody>,
) -> Res<(StatusCode, Json<CategorieAchatDto>)> {
    let c = st
        .ent
        .cg_creer_categorie_achat_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(c)))
}

async fn initialiser_categories(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<CategorieAchatDto>>> {
    Ok(Json(
        st.ent
            .cg_initialiser_categories_achat_a(s.etablissement_id, s.user_id, &s.role, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn desactiver_categorie(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .cg_desactiver_categorie_achat_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

// ── Fournisseurs ────────────────────────────────────────────────────────────────────────────────────────────────

async fn fournisseurs(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreFournisseurs>,
) -> Res<Json<Vec<FournisseurDto>>> {
    Ok(Json(
        st.ent
            .cg_fournisseurs_a(s.etablissement_id, s.user_id, &s.role, &f)
            .await
            .map_err(map_db)?,
    ))
}

async fn fournisseurs_choix(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<FournisseurChoixDto>>> {
    Ok(Json(
        st.ent
            .cg_fournisseurs_choix_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn creer_fournisseur(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreerFournisseurBody>,
) -> Res<(StatusCode, Json<FournisseurDetailDto>)> {
    let d = st
        .ent
        .cg_creer_fournisseur_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(d)))
}

async fn doublons(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<(DoublonFournisseurDto, DoublonFournisseurDto)>>> {
    Ok(Json(
        st.ent
            .cg_fournisseurs_doublons_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn vigilances_a_echoir(
    State(st): State<AppState>,
    s: EntSession,
    Query(h): Query<HorizonVigilance>,
) -> Res<Json<Vec<VigilanceDto>>> {
    Ok(Json(
        st.ent
            .cg_vigilances_a_echoir_a(s.etablissement_id, s.user_id, &s.role, h.jours, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn fournisseur(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FournisseurDetailDto>> {
    Ok(Json(
        st.ent
            .cg_fournisseur_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn modifier_fournisseur(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ModifierFournisseurBody>,
) -> Res<Json<FournisseurDetailDto>> {
    Ok(Json(
        st.ent
            .cg_modifier_fournisseur_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn bloquer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<Json<FournisseurDto>> {
    Ok(Json(
        st.ent
            .cg_bloquer_fournisseur_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn debloquer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FournisseurDto>> {
    Ok(Json(
        st.ent
            .cg_debloquer_fournisseur_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn archiver(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FournisseurDto>> {
    Ok(Json(
        st.ent
            .cg_archiver_fournisseur_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn ajouter_contact(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AjouterContactBody>,
) -> Res<(StatusCode, Json<Vec<ContactFournisseurDto>>)> {
    let l = st
        .ent
        .cg_ajouter_contact_fournisseur_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(l)))
}

async fn retirer_contact(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, contact)): Path<(Uuid, Uuid)>,
) -> Res<Json<Vec<ContactFournisseurDto>>> {
    Ok(Json(
        st.ent
            .cg_retirer_contact_fournisseur_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                contact,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn saisir_vigilance(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SaisirVigilanceBody>,
) -> Res<(StatusCode, Json<Vec<VigilanceDto>>)> {
    let l = st
        .ent
        .cg_saisir_vigilance_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(l)))
}

// ── Coordonnées bancaires ───────────────────────────────────────────────────────────────────────────────────────

async fn proposer_iban(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ProposerIbanBody>,
) -> Res<(StatusCode, Json<PropositionIbanDto>)> {
    let p = st
        .ent
        .cg_proposer_iban_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(p)))
}

async fn contre_appel(
    State(st): State<AppState>,
    s: EntSession,
    Path(banque): Path<Uuid>,
    Json(b): Json<ContreAppelBody>,
) -> Res<Json<BanqueFournisseurDto>> {
    Ok(Json(
        st.ent
            .cg_contre_appel_iban_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                banque,
                &b,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn valider_iban(
    State(st): State<AppState>,
    s: EntSession,
    Path(banque): Path<Uuid>,
) -> Res<Json<BanqueFournisseurDto>> {
    Ok(Json(
        st.ent
            .cg_valider_iban_a(s.etablissement_id, s.user_id, &s.role, banque, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn refuser_iban(
    State(st): State<AppState>,
    s: EntSession,
    Path(banque): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<Json<BanqueFournisseurDto>> {
    Ok(Json(
        st.ent
            .cg_refuser_iban_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                banque,
                &b,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

// ── CG3 : catalogue et demandes d'achat ──────────────────────────────────────────────────────────────────────────

async fn catalogue(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ArticleCatalogueDto>>> {
    Ok(Json(
        st.ent
            .cg_catalogue_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn creer_article(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreerArticleBody>,
) -> Res<(StatusCode, Json<ArticleCatalogueDto>)> {
    let a = st
        .ent
        .cg_creer_article_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(a)))
}

async fn modifier_article(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ModifierArticleBody>,
) -> Res<Json<ArticleCatalogueDto>> {
    Ok(Json(
        st.ent
            .cg_modifier_article_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn demandes(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreDemandes>,
) -> Res<Json<Vec<DemandeDto>>> {
    Ok(Json(
        st.ent
            .cg_demandes_a(s.etablissement_id, s.user_id, &s.role, &f)
            .await
            .map_err(map_db)?,
    ))
}

async fn demande(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DemandeDetailDto>> {
    Ok(Json(
        st.ent
            .cg_demande_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn creer_demande(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreerDemandeBody>,
) -> Res<(StatusCode, Json<DemandeDetailDto>)> {
    let d = st
        .ent
        .cg_creer_demande_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(d)))
}

async fn modifier_demande(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ModifierDemandeBody>,
) -> Res<Json<DemandeDetailDto>> {
    Ok(Json(
        st.ent
            .cg_modifier_demande_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn ajouter_devis(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AjouterDevisBody>,
) -> Res<(StatusCode, Json<DemandeDetailDto>)> {
    let d = st
        .ent
        .cg_ajouter_devis_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(d)))
}

async fn retirer_devis(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, devis)): Path<(Uuid, Uuid)>,
) -> Res<Json<DemandeDetailDto>> {
    Ok(Json(
        st.ent
            .cg_retirer_devis_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                devis,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn soumettre_demande(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SoumettreDemandeBody>,
) -> Res<Json<DemandeDetailDto>> {
    Ok(Json(
        st.ent
            .cg_soumettre_demande_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn valider_demande(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionDemandeBody>,
) -> Res<Json<DemandeDetailDto>> {
    Ok(Json(
        st.ent
            .cg_valider_demande_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn refuser_demande(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionDemandeBody>,
) -> Res<Json<DemandeDetailDto>> {
    Ok(Json(
        st.ent
            .cg_decider_demande_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                false,
                &b,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn renvoyer_demande(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionDemandeBody>,
) -> Res<Json<DemandeDetailDto>> {
    Ok(Json(
        st.ent
            .cg_decider_demande_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                true,
                &b,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn annuler_demande(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionDemandeBody>,
) -> Res<Json<DemandeDetailDto>> {
    Ok(Json(
        st.ent
            .cg_annuler_demande_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

// ── CG4 : commandes, engagements, réceptions, contrats ─────────────────────────────────────────────────────────

async fn commandes(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreCommandes>,
) -> Res<Json<Vec<CommandeDto>>> {
    Ok(Json(
        st.ent
            .cg_commandes_a(s.etablissement_id, s.user_id, &s.role, &f)
            .await
            .map_err(map_db)?,
    ))
}

async fn commande(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<CommandeDetailDto>> {
    Ok(Json(
        st.ent
            .cg_commande_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn creer_commande(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreerCommandeBody>,
) -> Res<(StatusCode, Json<CommandeDetailDto>)> {
    let c = st
        .ent
        .cg_creer_commande_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(c)))
}

async fn envoyer_commande(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<CommandeDetailDto>> {
    Ok(Json(
        st.ent
            .cg_envoyer_commande_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn annuler_commande(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionDemandeBody>,
) -> Res<Json<CommandeDetailDto>> {
    Ok(Json(
        st.ent
            .cg_annuler_commande_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn solder_commande(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionDemandeBody>,
) -> Res<Json<CommandeDetailDto>> {
    Ok(Json(
        st.ent
            .cg_solder_commande_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn ajuster_engagement(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AjusterEngagementBody>,
) -> Res<Json<AjustementEngagementDto>> {
    Ok(Json(
        st.ent
            .cg_ajuster_engagement_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn suivi_receptions(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<SuiviReceptionsDto>> {
    Ok(Json(
        st.ent
            .cg_suivi_receptions_a(s.etablissement_id, s.user_id, &s.role, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn regler_receptions(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ReglerReceptionsBody>,
) -> Res<Json<SuiviReceptionsDto>> {
    Ok(Json(
        st.ent
            .cg_regler_receptions_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn recevoir_colis(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<RecevoirColisBody>,
) -> Res<Json<SuiviReceptionsDto>> {
    Ok(Json(
        st.ent
            .cg_recevoir_colis_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn traiter_colis(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TraiterColisBody>,
) -> Res<Json<SuiviReceptionsDto>> {
    Ok(Json(
        st.ent
            .cg_traiter_colis_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn denrees(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<DenreeDto>>> {
    Ok(Json(
        st.ent
            .cg_denrees_a(s.etablissement_id, s.user_id, &s.role, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn creer_denree(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreerDenreeBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = st
        .ent
        .cg_creer_denree_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn prix_denree(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PrixDenreeBody>,
) -> Res<StatusCode> {
    st.ent
        .cg_prix_denree_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn commander_denrees(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CommanderDenreesBody>,
) -> Res<(StatusCode, Json<CommandeDetailDto>)> {
    let c = st
        .ent
        .cg_commander_denrees_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(c)))
}

async fn enregistrer_reception(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EnregistrerReceptionBody>,
) -> Res<(StatusCode, Json<ReceptionResultatDto>)> {
    let r = st
        .ent
        .cg_enregistrer_reception_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

async fn reliquats(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ReliquatDto>>> {
    Ok(Json(
        st.ent
            .cg_reliquats_a(s.etablissement_id, s.user_id, &s.role, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn contrats(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ContratDto>>> {
    Ok(Json(
        st.ent
            .cg_contrats_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn contrat(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ContratDetailDto>> {
    Ok(Json(
        st.ent
            .cg_contrat_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn creer_contrat(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreerContratBody>,
) -> Res<(StatusCode, Json<ContratDetailDto>)> {
    let c = st
        .ent
        .cg_creer_contrat_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(c)))
}

async fn resilier_contrat(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionDemandeBody>,
) -> Res<Json<ContratDetailDto>> {
    Ok(Json(
        st.ent
            .cg_resilier_contrat_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Deserialize)]
struct HorizonContrats {
    #[serde(default = "horizon_contrats_defaut")]
    jours: i64,
}

fn horizon_contrats_defaut() -> i64 {
    90
}

async fn contrats_a_echoir(
    State(st): State<AppState>,
    s: EntSession,
    Query(h): Query<HorizonContrats>,
) -> Res<Json<Vec<ContratDto>>> {
    Ok(Json(
        st.ent
            .cg_contrats_a_echoir_a(s.etablissement_id, s.user_id, &s.role, h.jours, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn commander_echeance(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, echeance)): Path<(Uuid, Uuid)>,
) -> Res<(StatusCode, Json<CommandeDetailDto>)> {
    let c = st
        .ent
        .cg_commander_echeance_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            echeance,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(c)))
}

// ── CG6 : factures fournisseurs ─────────────────────────────────────────────────────────────────────────────────

// ── CG6 : factures fournisseurs, litiges, fusion ───────────────────────────────────────────────────────────────

async fn factures(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreFactures>,
) -> Res<Json<Vec<FactureFournisseurDto>>> {
    Ok(Json(
        st.ent
            .cg_factures_a(s.etablissement_id, s.user_id, &s.role, &f)
            .await
            .map_err(map_db)?,
    ))
}

async fn facture(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FactureDetailDto>> {
    Ok(Json(
        st.ent
            .cg_facture_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn deposer_facture(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DeposerFactureBody>,
) -> Res<(StatusCode, Json<FactureDetailDto>)> {
    let d = st
        .ent
        .cg_deposer_facture_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(d)))
}

async fn rapprocher_facture(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FactureDetailDto>> {
    Ok(Json(
        st.ent
            .cg_rapprocher_facture_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn accepter_ecart(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionDemandeBody>,
) -> Res<Json<FactureDetailDto>> {
    Ok(Json(
        st.ent
            .cg_accepter_ecart_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn debloquer_facture(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionDemandeBody>,
) -> Res<Json<FactureDetailDto>> {
    Ok(Json(
        st.ent
            .cg_debloquer_facture_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn bon_a_payer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FactureDetailDto>> {
    Ok(Json(
        st.ent
            .cg_bon_a_payer_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn annuler_facture(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionDemandeBody>,
) -> Res<Json<FactureDetailDto>> {
    Ok(Json(
        st.ent
            .cg_annuler_facture_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn ouvrir_litige(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<OuvrirLitigeBody>,
) -> Res<Json<FactureDetailDto>> {
    Ok(Json(
        st.ent
            .cg_ouvrir_litige_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn echange_litige(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EchangeLitigeBody>,
) -> Res<Json<FactureDetailDto>> {
    Ok(Json(
        st.ent
            .cg_echange_litige_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn clore_litige(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ClorreLitigeBody>,
) -> Res<Json<FactureDetailDto>> {
    Ok(Json(
        st.ent
            .cg_clore_litige_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn fusionner_fournisseur(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<FusionnerFournisseursBody>,
) -> Res<Json<PropositionFusionDto>> {
    Ok(Json(
        st.ent
            .cg_fusionner_fournisseurs_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn fusions(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<PropositionFusionDto>>> {
    Ok(Json(
        st.ent
            .cg_fusions_a_decider_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn confirmer_fusion(
    State(st): State<AppState>,
    s: EntSession,
    Path(fusion): Path<Uuid>,
) -> Res<Json<PropositionFusionDto>> {
    Ok(Json(
        st.ent
            .cg_confirmer_fusion_a(s.etablissement_id, s.user_id, &s.role, fusion, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn refuser_fusion(
    State(st): State<AppState>,
    s: EntSession,
    Path(fusion): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<Json<PropositionFusionDto>> {
    Ok(Json(
        st.ent
            .cg_refuser_fusion_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                fusion,
                &b,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn annuler_fusion(
    State(st): State<AppState>,
    s: EntSession,
    Path(fusion): Path<Uuid>,
) -> Res<Json<PropositionFusionDto>> {
    Ok(Json(
        st.ent
            .cg_annuler_fusion_a(s.etablissement_id, s.user_id, &s.role, fusion, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

// ── CG7a : lots de paiement ─────────────────────────────────────────────────────────────────────────────────────

async fn emetteur(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Option<EmetteurVirementDto>>> {
    Ok(Json(
        st.ent
            .cg_emetteur_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn definir_emetteur(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DefinirEmetteurBody>,
) -> Res<(StatusCode, Json<EmetteurVirementDto>)> {
    let d = st
        .ent
        .cg_definir_emetteur_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(d)))
}

#[derive(Deserialize)]
struct HorizonQuery {
    horizon_jours: Option<i32>,
}

async fn a_payer(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<HorizonQuery>,
) -> Res<Json<Vec<FacturePayableDto>>> {
    Ok(Json(
        st.ent
            .cg_a_payer_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                q.horizon_jours,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn lots(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreLots>,
) -> Res<Json<Vec<LotPaiementDto>>> {
    Ok(Json(
        st.ent
            .cg_lots_a(s.etablissement_id, s.user_id, &s.role, &f)
            .await
            .map_err(map_db)?,
    ))
}

async fn lot(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<LotDetailDto>> {
    Ok(Json(
        st.ent
            .cg_lot_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn preparer_lot(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<PreparerLotBody>,
) -> Res<(StatusCode, Json<LotDetailDto>)> {
    let d = st
        .ent
        .cg_preparer_lot_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(d)))
}

async fn soumettre_lot(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<LotDetailDto>> {
    Ok(Json(
        st.ent
            .cg_soumettre_lot_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn valider_lot(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ValiderLotBody>,
) -> Res<Json<LotDetailDto>> {
    Ok(Json(
        st.ent
            .cg_valider_lot_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn fichier_lot(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FichierVirementDto>> {
    Ok(Json(
        st.ent
            .cg_fichier_lot_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn remettre_lot(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RemettreLotBody>,
) -> Res<Json<LotDetailDto>> {
    Ok(Json(
        st.ent
            .cg_remettre_lot_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn annuler_lot(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AnnulerLotBody>,
) -> Res<Json<LotDetailDto>> {
    Ok(Json(
        st.ent
            .cg_annuler_lot_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}
