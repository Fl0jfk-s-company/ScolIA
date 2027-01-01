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
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/pilotage/indicateurs", get(catalogue))
        .route("/pilotage/indicateurs/{code}", put(parametrer))
        .route("/pilotage/indicateurs/{code}/fiche", get(fiche))
        .route("/pilotage/indicateurs/{code}/serie", get(serie))
        .route("/pilotage/ma-classe", get(ma_classe))
        .route("/pilotage/resume", get(resume).put(regler_resume))
        .route("/pilotage/profils", get(profils))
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
        .route("/pilotage/destinataires", get(destinataires).post(destinataire_ajouter))
        .route("/pilotage/destinataires/{id}", axum::routing::delete(destinataire_retirer))
        .route("/pilotage/signalements", get(signalements).post(signaler))
        .route("/pilotage/signalements/{id}", put(signalement_traiter))
        .route("/pilotage/consultations", get(consultations))
        .route("/pilotage/vigies", get(vigies).put(regler_vigie))
        .route("/pilotage/rapports", get(rapports).post(creer_rapport))
        .route("/pilotage/rapports/{id}", get(rapport).put(suite_rapport))
        .route("/pilotage/rapports/{id}/sections", put(section_rapport))
        .route("/pilotage/rapports/{id}/figer", post(figer_rapport))
        .route("/pilotage/rapports/{id}/document", get(document_rapport))
        .route("/pilotage/campagnes", get(campagnes).post(ouvrir_campagne))
        .route("/pilotage/campagnes/{id}", get(lignes_campagne).put(saisir_ligne))
        .route("/pilotage/campagnes/{id}/etape", post(etape_campagne))
        .route("/pilotage/concordance", get(concordance_lots).post(concordance_importer))
        .route("/pilotage/externe", post(externe_importer).delete(externe_retirer))
        .route("/pilotage/concordance/{id}", get(concordance_ecarts))
        .route("/pilotage/concordance/ecarts/{id}", put(concordance_expliquer))
        .route("/pilotage/alertes", get(alertes))
        .route("/pilotage/alertes/{id}", put(suivre_alerte))
        .route("/pilotage/objectifs", get(objectifs).post(fixer_objectif))
        .route("/pilotage/objectifs/{id}", put(statut_objectif))
        .route("/pilotage/exports", get(exports))
        .route("/pilotage/mon-activite", get(mon_activite))
        .route("/pilotage/activite-personnels", get(activite_liste))
        .route("/pilotage/activite-personnels/{code}", put(activite_activer))
        .route("/pilotage/activite-personnels/{code}/attestations", post(activite_attester))
        .route("/pilotage/activite-personnels/{code}/valeurs", get(activite_valeurs))
        .route("/pilotage/attestations-activite/{id}", axum::routing::delete(activite_retirer_attestation))
        .route("/pilotage/publiables", get(publiables))
        .route("/pilotage/publications", get(publications).post(publier))
        .route("/pilotage/publications/{id}", axum::routing::delete(retirer_publication))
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
    #[serde(default)]
    destinataire_id: Option<Uuid>,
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

#[derive(Debug, Deserialize)]
struct RetraitExterne {
    code: String,
    periode_id: Uuid,
}

#[derive(Debug, Serialize)]
struct NombreRepris {
    cellules: u64,
}

async fn externe_importer(State(st): State<AppState>, s: EntSession, Json(b): Json<ImporterConcordanceBody>) -> Res<Json<NombreRepris>> {
    let n = st.ent.pilotage_externe_importer(s.etablissement_id, s.user_id, &s.role, &b.source, b.periode_id, &b.texte).await.map_err(map_db)?;
    Ok(Json(NombreRepris { cellules: n as u64 }))
}

async fn externe_retirer(State(st): State<AppState>, s: EntSession, Query(f): Query<RetraitExterne>) -> Res<Json<NombreRepris>> {
    let n = st.ent.pilotage_externe_retirer(s.etablissement_id, s.user_id, &s.role, &f.code, f.periode_id).await.map_err(map_db)?;
    Ok(Json(NombreRepris { cellules: n }))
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
        externe: c.externe.into_iter().map(|e| ValeurExterneDto { modalite_id: e.modalite_id, cellule: e.cellule, valeur: e.valeur, source: e.source }).collect(),
        mention: c.mention,
    }))
}

#[derive(Debug, Deserialize)]
struct FiltreSerie {
    periode_id: Uuid,
}

async fn serie(State(st): State<AppState>, s: EntSession, Path(code): Path<String>, Query(f): Query<FiltreSerie>) -> Res<Json<Vec<PointSerieDto>>> {
    let points = st.ent.pilotage_serie(s.etablissement_id, s.user_id, &s.role, &code, f.periode_id).await.map_err(map_db)?;
    let sans = HashMap::new();
    Ok(Json(points.into_iter().map(|p| PointSerieDto { debut: p.debut, fin: p.fin, valeur: en_dto(p.valeur, &sans) }).collect()))
}

async fn ma_classe(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ent_db::pilotage_resume::MaClassePilotage>>> {
    st.ent.pilotage_ma_classe_for_actor(s.etablissement_id, s.user_id, &s.role).await.map(Json).map_err(map_db)
}

#[derive(Debug, serde::Serialize, Deserialize)]
struct Abonnement {
    actif: bool,
}

async fn resume(State(st): State<AppState>, s: EntSession) -> Res<Json<Abonnement>> {
    let actif = st.ent.pilotage_resume_abonne(s.etablissement_id, s.user_id, &s.role).await.map_err(map_db)?;
    Ok(Json(Abonnement { actif }))
}

async fn regler_resume(State(st): State<AppState>, s: EntSession, Json(a): Json<Abonnement>) -> Res<StatusCode> {
    st.ent.pilotage_resume_abonner(s.etablissement_id, s.user_id, &s.role, a.actif).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn fiche(State(st): State<AppState>, s: EntSession, Path(code): Path<String>) -> Res<Json<ent_db::pilotage_pi1::FicheIndicateur>> {
    st.ent.pilotage_fiche(s.etablissement_id, s.user_id, &s.role, &code).await.map(Json).map_err(map_db)
}

async fn profils(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<&'static str>>> {
    st.ent.pilotage_profils(s.etablissement_id, s.user_id, &s.role).await.map(Json).map_err(map_db)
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
    let mut tuiles = Vec::with_capacity(t.tuiles.len());
    for x in t.tuiles {
        let mention = st.ent.pilotage_mention_simulation_de(s.etablissement_id, &x.code).await.map_err(map_db)?;
        tuiles.push(TuileDto {
            code: x.code,
            libelle: x.libelle,
            largeur: x.largeur,
            epinglee: x.epinglee,
            mention,
            valeurs: x.valeurs.map(|v| v.into_iter().map(|y| en_dto(y, &l)).collect()),
        });
    }
    Ok(Json(TableauDto {
        profil: t.profil,
        modele_etablissement: t.modele_etablissement,
        periode_id: f.periode_id,
        tuiles,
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

async fn activite_liste(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ActiviteIndicateurDto>>> {
    let l = st.ent.pilotage_activite_liste(s.etablissement_id, s.user_id, &s.role).await.map_err(map_db)?;
    Ok(Json(
        l.into_iter()
            .map(|i| ActiviteIndicateurDto {
                code: i.code,
                libelle: i.libelle,
                actif: i.actif,
                attestations: i
                    .attestations
                    .into_iter()
                    .map(|a| AttestationActiviteDto { id: a.id, nature: a.nature, date_acte: a.date_acte, instance_libelle: a.instance_libelle })
                    .collect(),
                manque: i.manque,
            })
            .collect(),
    ))
}

async fn activite_attester(
    State(st): State<AppState>,
    s: EntSession,
    Path(code): Path<String>,
    Json(b): Json<AttesterActiviteBody>,
) -> Res<StatusCode> {
    st.ent
        .pilotage_activite_attester(s.etablissement_id, s.user_id, &s.role, &code, &b.nature, b.date_acte, b.instance.as_deref())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn activite_retirer_attestation(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent.pilotage_activite_retirer_attestation(s.etablissement_id, s.user_id, &s.role, id).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn activite_activer(
    State(st): State<AppState>,
    s: EntSession,
    Path(code): Path<String>,
    Json(b): Json<ActiverActiviteBody>,
) -> Res<StatusCode> {
    st.ent.pilotage_activite_activer(s.etablissement_id, s.user_id, &s.role, &code, b.actif).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn activite_valeurs(State(st): State<AppState>, s: EntSession, Path(code): Path<String>) -> Res<Json<Vec<LigneActiviteDto>>> {
    let l = st.ent.pilotage_activite_valeurs(s.etablissement_id, s.user_id, &s.role, &code).await.map_err(map_db)?;
    Ok(Json(l.into_iter().map(|l| LigneActiviteDto { libelle: l.libelle, masque: l.masque, valeur: l.valeur, detail: l.detail }).collect()))
}

async fn mon_activite(State(st): State<AppState>, s: EntSession) -> Res<Json<MonActiviteDto>> {
    let jour = domain_eleve::horloge::jour_paris();
    let a = st.ent.pilotage_mon_activite(s.etablissement_id, s.user_id, &s.role, jour).await.map_err(map_db)?;
    Ok(Json(MonActiviteDto {
        appels_annee: a.appels_annee,
        appels_mois: a.appels_mois,
        cahier_annee: a.cahier_annee,
        cahier_mois: a.cahier_mois,
        notes_annee: a.notes_annee,
        notes_mois: a.notes_mois,
    }))
}

#[derive(Debug, Deserialize)]
struct FiltrePubliables {
    periode_id: Uuid,
}

fn chiffre(c: ent_db::pilotage_pi9::ChiffrePublie) -> ChiffrePublieDto {
    ChiffrePublieDto { indicateur_code: c.indicateur_code, libelle: c.libelle, valeur: c.valeur }
}

async fn publiables(State(st): State<AppState>, s: EntSession, Query(f): Query<FiltrePubliables>) -> Res<Json<Vec<ChiffrePublieDto>>> {
    let l = st.ent.pilotage_publiables(s.etablissement_id, s.user_id, &s.role, f.periode_id).await.map_err(map_db)?;
    Ok(Json(l.into_iter().map(chiffre).collect()))
}

/// Tout membre connecté de l'établissement, familles comprises : uniquement des chiffres figés par la direction.
async fn publications(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<PublicationDto>>> {
    let l = st.ent.pilotage_publications(s.etablissement_id).await.map_err(map_db)?;
    Ok(Json(
        l.into_iter()
            .map(|p| PublicationDto {
                id: p.id,
                titre: p.titre,
                presentation: p.presentation,
                publiee_le: date_heure_fr(p.publiee_le),
                periode: format!("{} au {}", p.debut.format("%d/%m/%Y"), p.fin.format("%d/%m/%Y")),
                chiffres: p.chiffres.into_iter().map(chiffre).collect(),
            })
            .collect(),
    ))
}

async fn publier(State(st): State<AppState>, s: EntSession, Json(b): Json<PublierBody>) -> Res<StatusCode> {
    st.ent
        .pilotage_publier(s.etablissement_id, s.user_id, &s.role, b.periode_id, &b.titre, &b.presentation, &b.codes, b.confirme)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn retirer_publication(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent.pilotage_retirer_publication(s.etablissement_id, s.user_id, &s.role, id).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

fn date_heure_fr(d: chrono::DateTime<chrono::Utc>) -> String {
    (d + chrono::Duration::hours(domain_eleve::horloge::decalage_paris_heures(d))).format("%d/%m/%Y %H:%M").to_string()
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

async fn destinataires(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<DestinataireDto>>> {
    let l = st.ent.pilotage_destinataires(s.etablissement_id, s.user_id, &s.role).await.map_err(map_db)?;
    Ok(Json(l.into_iter().map(|d| DestinataireDto { id: d.id, libelle: d.libelle, base_legale: d.base_legale }).collect()))
}

async fn destinataire_ajouter(State(st): State<AppState>, s: EntSession, Json(b): Json<DestinataireSaisie>) -> Res<StatusCode> {
    st.ent.pilotage_destinataire_ajouter(s.etablissement_id, s.user_id, &s.role, &b.libelle, &b.base_legale).await.map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn destinataire_retirer(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent.pilotage_destinataire_retirer(s.etablissement_id, s.user_id, &s.role, id).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn signalements(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<SignalementDto>>> {
    let l = st.ent.pilotage_signalements(s.etablissement_id, s.user_id, &s.role).await.map_err(map_db)?;
    Ok(Json(
        l.into_iter()
            .map(|x| SignalementDto { id: x.id, indicateur_code: x.indicateur_code, motif: x.motif, date: date_heure_fr(x.signale_le), reponse: x.reponse })
            .collect(),
    ))
}

async fn signaler(State(st): State<AppState>, s: EntSession, Json(b): Json<SignalementSaisie>) -> Res<StatusCode> {
    st.ent.pilotage_signaler(s.etablissement_id, s.user_id, &s.role, &b.indicateur_code, &b.motif).await.map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn signalement_traiter(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<ReponseSignalement>) -> Res<StatusCode> {
    st.ent.pilotage_signalement_traiter(s.etablissement_id, s.user_id, &s.role, id, &b.reponse).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn consultations(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ConsultationDto>>> {
    let l = st.ent.pilotage_consultations(s.etablissement_id, s.user_id, &s.role).await.map_err(map_db)?;
    Ok(Json(
        l.into_iter()
            .map(|c| ConsultationDto { auteur: c.auteur, intention: c.intention, refusee: c.refusee, date: date_heure_fr(c.cree_le) })
            .collect(),
    ))
}

async fn exporter(State(st): State<AppState>, s: EntSession, Query(f): Query<FiltreValeurs>) -> Res<impl axum::response::IntoResponse> {
    st.ent.exiger_passkey_recente(s.etablissement_id, s.user_id, s.session_id).await.map_err(map_db)?;
    let csv = st.ent.pilotage_exporter(s.etablissement_id, s.user_id, &s.role, &f.code, f.periode_id, f.destinataire_id).await.map_err(map_db)?;
    Ok((
        [
            (axum::http::header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (axum::http::header::CONTENT_DISPOSITION, "attachment; filename=\"pilotage.csv\"".to_string()),
            (axum::http::header::CACHE_CONTROL, "private, no-store".to_string()),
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
                destinataire: e.destinataire,
            })
            .collect(),
    ))
}

async fn vigies(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<VigieDto>>> {
    let l = st.ent.pilotage_vigies(s.etablissement_id, s.user_id, &s.role).await.map_err(map_db)?;
    Ok(Json(l.into_iter().map(|v| VigieDto { indicateur_code: v.indicateur_code, sens: v.sens, seuil: v.seuil, active: v.active, regle: v.regle }).collect()))
}

async fn regler_vigie(State(st): State<AppState>, s: EntSession, Json(b): Json<VigieDto>) -> Res<StatusCode> {
    st.ent
        .pilotage_vigie_regler(s.etablissement_id, s.user_id, &s.role, &b.indicateur_code, &b.sens, b.seuil, b.active, &b.regle)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn alertes(State(st): State<AppState>, s: EntSession, Query(f): Query<FiltrePeriode>) -> Res<Json<Vec<AlerteVigieDto>>> {
    let l = st.ent.pilotage_vigies_alertes(s.etablissement_id, s.user_id, &s.role, f.periode_id).await.map_err(map_db)?;
    Ok(Json(
        l.into_iter()
            .map(|a| AlerteVigieDto {
                id: a.id,
                indicateur_code: a.indicateur_code,
                sens: a.sens,
                seuil: a.seuil,
                valeur: a.valeur,
                etat: a.etat,
                commentaire: a.commentaire,
                periode: format!("{} au {}", a.debut.format("%d/%m/%Y"), a.fin.format("%d/%m/%Y")),
            })
            .collect(),
    ))
}

async fn suivre_alerte(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<SuivreAlerteBody>) -> Res<StatusCode> {
    st.ent
        .pilotage_vigie_suivre(s.etablissement_id, s.user_id, &s.role, id, &b.etat, b.commentaire.as_deref())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn objectifs(State(st): State<AppState>, s: EntSession, Query(f): Query<FiltrePeriode>) -> Res<Json<Vec<ObjectifDto>>> {
    let l = st.ent.pilotage_objectifs(s.etablissement_id, s.user_id, &s.role).await.map_err(map_db)?;
    let mut sortie = Vec::with_capacity(l.len());
    for o in l {
        let valeur_actuelle = st
            .ent
            .pilotage_mesure(s.etablissement_id, s.user_id, &s.role, &o.indicateur_code, f.periode_id)
            .await
            .map_err(map_db)?;
        sortie.push(ObjectifDto {
            id: o.id,
            intitule: o.intitule,
            axe: o.axe,
            responsable: o.responsable,
            indicateur_code: o.indicateur_code,
            valeur_depart: o.valeur_depart,
            cible: o.cible,
            echeance: o.echeance,
            statut: o.statut,
            version: o.version,
            adopte_le: o.adopte_le,
            instance_reference: o.instance_reference,
            valeur_actuelle,
        });
    }
    Ok(Json(sortie))
}

async fn fixer_objectif(State(st): State<AppState>, s: EntSession, Json(b): Json<FixerObjectifBody>) -> Res<StatusCode> {
    let o = ent_db::pilotage_pi8::NouvelObjectif {
        intitule: b.intitule,
        axe: b.axe,
        responsable: b.responsable,
        indicateur_code: b.indicateur_code,
        valeur_depart: b.valeur_depart,
        cible: b.cible,
        echeance: b.echeance,
    };
    st.ent.pilotage_objectif_fixer(s.etablissement_id, s.user_id, &s.role, o, b.precedent_id).await.map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn statut_objectif(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<StatutObjectifBody>) -> Res<StatusCode> {
    st.ent
        .pilotage_objectif_statut(s.etablissement_id, s.user_id, &s.role, id, &b.statut, b.adopte_le, b.texte.as_deref())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn concordance_lots(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<LotConcordanceDto>>> {
    let l = st.ent.pilotage_concordance_lots(s.etablissement_id, s.user_id, &s.role).await.map_err(map_db)?;
    Ok(Json(
        l.into_iter()
            .map(|x| LotConcordanceDto {
                id: x.id,
                source: x.source,
                periode: format!("{} au {}", x.debut.format("%d/%m/%Y"), x.fin.format("%d/%m/%Y")),
                date: date_heure_fr(x.importe_le),
                total: x.total,
                identiques: x.identiques,
                a_expliquer: x.a_expliquer,
            })
            .collect(),
    ))
}

async fn concordance_importer(State(st): State<AppState>, s: EntSession, Json(b): Json<ImporterConcordanceBody>) -> Res<StatusCode> {
    st.ent
        .pilotage_concordance_importer(s.etablissement_id, s.user_id, &s.role, &b.source, b.periode_id, &b.texte)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn concordance_ecarts(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<EcartConcordanceDto>>> {
    let l = st.ent.pilotage_concordance_ecarts(s.etablissement_id, s.user_id, &s.role, id).await.map_err(map_db)?;
    Ok(Json(
        l.into_iter()
            .map(|e| EcartConcordanceDto {
                id: e.id,
                indicateur_code: e.indicateur_code,
                cellule: e.cellule,
                valeur_source: e.valeur_source,
                valeur_scolia: e.valeur_scolia,
                cause: e.cause,
                commentaire: e.commentaire,
            })
            .collect(),
    ))
}

async fn concordance_expliquer(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<ExpliquerEcartBody>) -> Res<StatusCode> {
    st.ent
        .pilotage_concordance_expliquer(s.etablissement_id, s.user_id, &s.role, id, &b.cause, b.commentaire.as_deref())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

fn rapport_dto(r: ent_db::pilotage_pi6::Rapport) -> RapportDto {
    RapportDto {
        id: r.id,
        trame: r.trame,
        titre: r.titre,
        etat: r.etat,
        instance_libelle: r.instance_libelle,
        seance_le: r.seance_le,
        reference_deliberation: r.reference_deliberation,
    }
}

async fn rapports(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<RapportDto>>> {
    let l = st.ent.pilotage_rapports(s.etablissement_id, s.user_id, &s.role).await.map_err(map_db)?;
    Ok(Json(l.into_iter().map(rapport_dto).collect()))
}

async fn creer_rapport(State(st): State<AppState>, s: EntSession, Json(b): Json<CreerRapportBody>) -> Res<StatusCode> {
    st.ent.pilotage_rapport_creer(s.etablissement_id, s.user_id, &s.role, &b.trame, b.periode_id).await.map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn rapport(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<RapportDetailDto>> {
    let d = st.ent.pilotage_rapport(s.etablissement_id, s.user_id, &s.role, id).await.map_err(map_db)?;
    Ok(Json(RapportDetailDto {
        rapport: rapport_dto(d.rapport),
        sections: d
            .sections
            .into_iter()
            .map(|(x, chiffres)| SectionRapportDto { id: x.id, titre: x.titre, texte: x.texte, indicateur_code: x.indicateur_code, chiffres })
            .collect(),
        errata: d.errata.into_iter().map(|(t, date)| (date_heure_fr(date), t)).collect(),
    }))
}

async fn section_rapport(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<SectionBody>) -> Res<StatusCode> {
    st.ent
        .pilotage_rapport_section(s.etablissement_id, s.user_id, &s.role, id, b.id, &b.titre, &b.texte, b.indicateur_code.as_deref(), b.retirer)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn figer_rapport(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent.pilotage_rapport_figer(s.etablissement_id, s.user_id, &s.role, id).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn suite_rapport(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<SuiteRapportBody>) -> Res<StatusCode> {
    st.ent
        .pilotage_rapport_suite(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.instance_libelle.as_deref(),
            b.seance_le,
            b.reference_deliberation.as_deref(),
            b.erratum.as_deref(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn document_rapport(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<impl axum::response::IntoResponse> {
    let html = st.ent.pilotage_rapport_html(s.etablissement_id, s.user_id, &s.role, id).await.map_err(map_db)?;
    Ok((
        [
            (axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8".to_string()),
            (axum::http::header::CONTENT_DISPOSITION, "attachment; filename=\"rapport.html\"".to_string()),
            (axum::http::header::CACHE_CONTROL, "private, no-store".to_string()),
        ],
        html,
    ))
}

async fn campagnes(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<CampagneDto>>> {
    let l = st.ent.pilotage_campagnes(s.etablissement_id, s.user_id, &s.role).await.map_err(map_db)?;
    Ok(Json(
        l.into_iter()
            .map(|c| CampagneDto {
                id: c.id,
                modele: c.modele,
                libelle: c.libelle,
                echeance: c.echeance,
                etat: c.etat,
                version: c.version,
                transmise_le: c.transmise_le,
                canal: c.canal,
                date_reference: c.date_reference,
                entres_apres: c.entres_apres,
                sortis_apres: c.sortis_apres,
            })
            .collect(),
    ))
}

async fn ouvrir_campagne(State(st): State<AppState>, s: EntSession, Json(b): Json<OuvrirCampagneBody>) -> Res<StatusCode> {
    st.ent
        .pilotage_campagne_ouvrir(s.etablissement_id, s.user_id, &s.role, &b.modele, b.periode_id, b.echeance, b.precedent_id, b.motif.as_deref())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn lignes_campagne(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<LigneEnqueteDto>>> {
    let l = st.ent.pilotage_campagne_lignes(s.etablissement_id, s.user_id, &s.role, id).await.map_err(map_db)?;
    Ok(Json(
        l.into_iter()
            .map(|x| LigneEnqueteDto { id: x.id, rubrique: x.rubrique, valeur: x.valeur, source: x.source, explication: x.explication, precedent: x.precedent })
            .collect(),
    ))
}

async fn saisir_ligne(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<SaisirLigneBody>) -> Res<StatusCode> {
    st.ent
        .pilotage_campagne_saisir(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.ligne_id,
            b.rubrique.as_deref(),
            b.valeur.as_deref(),
            b.explication.as_deref(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn etape_campagne(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<EtapeCampagneBody>) -> Res<StatusCode> {
    st.ent
        .pilotage_campagne_etape(s.etablissement_id, s.user_id, &s.role, id, &b.etape, b.date, b.texte.as_deref())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
