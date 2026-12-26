//! Routes `/structure/calendrier/*`, `/structure/semaines/*` et `/structure/fermetures/*` du
//! socle 5, lot S3 : calendrier de l'année, semaines A/B, jours cibles, fermetures exceptionnelles.
//!
//! Aucune règle ici : droits (`referentiel.lire` / `referentiel.gerer`, fermetures réservées à la
//! direction et à l'administrateur), cloisonnement (établissement de la session, jamais du corps),
//! validations, journal et événements sont dans `ent-db`. La déclaration d'une fermeture et
//! l'adoption du calendrier officiel sont des **aperçus par défaut** : il faut `apercu: false`
//! pour écrire.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::structure_calendrier::{
    modele_saisie, Cible, Comparaison, Evenement, EvenementModif, EvenementSaisie, FermetureModif,
    FermetureSaisie, HistoriqueFermeture, Jour, JourService, ModeleSaisie, RapportAdoption,
    RegleSemaineSaisie, ResultatEvenement, ResultatFermeture, SemainesVue,
};
use ent_db::calendrier_ics::RapportImportIcs;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/structure/calendrier/evenements",
            get(evenements).post(evenement_creer),
        )
        .route(
            "/structure/calendrier/evenements/{id}",
            get(evenement).put(evenement_modifier),
        )
        .route(
            "/structure/calendrier/evenements/{id}/annuler",
            post(evenement_annuler),
        )
        .route(
            "/structure/calendrier/evenements/{id}/retablir",
            post(evenement_retablir),
        )
        .route("/structure/calendrier/adoption", post(adopter))
        .route("/structure/calendrier/import-ics", post(importer_ics))
        .route("/structure/calendrier/modele-saisie", get(modele))
        .route("/structure/calendrier/jour", get(jour))
        .route("/structure/calendrier/jours", get(jours))
        .route(
            "/structure/calendrier/services/{service}/jour",
            get(jour_service),
        )
        .route("/structure/calendrier/comparaison", get(comparaison))
        .route("/structure/semaines", get(semaines).put(semaines_definir))
        .route("/structure/semaines/forcer", post(semaine_forcer))
        .route("/structure/semaines/liberer", post(semaine_liberer))
        .route("/structure/fermetures", post(fermeture_declarer))
        .route("/structure/fermetures/{id}", put(fermeture_modifier))
        .route("/structure/fermetures/{id}/lever", post(fermeture_lever))
        .route(
            "/structure/fermetures/{id}/historique",
            get(fermeture_historique),
        )
}

// ───── Événements ─────

#[derive(Debug, Deserialize)]
struct EvenementsQuery {
    annee_id: Uuid,
    du: Option<NaiveDate>,
    au: Option<NaiveDate>,
    #[serde(default)]
    annules: bool,
}

async fn evenements(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<EvenementsQuery>,
) -> Res<Json<Vec<Evenement>>> {
    let plage = match (q.du, q.au) {
        (Some(d), Some(a)) => Some((d, a)),
        (None, None) => None,
        _ => return Err((StatusCode::BAD_REQUEST, "du et au vont ensemble".into())),
    };
    Ok(Json(
        s.ent
            .structure_calendrier_evenements(&acteur(&session), q.annee_id, plage, q.annules)
            .await
            .map_err(map_db)?,
    ))
}

async fn evenement(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Evenement>> {
    Ok(Json(
        s.ent
            .structure_calendrier_evenement(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn evenement_creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<EvenementSaisie>,
) -> Res<(StatusCode, Json<ResultatEvenement>)> {
    let r = s
        .ent
        .structure_calendrier_evenement_creer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

async fn evenement_modifier(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EvenementModif>,
) -> Res<Json<ResultatEvenement>> {
    Ok(Json(
        s.ent
            .structure_calendrier_evenement_modifier(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct MotifBody {
    motif: String,
}

async fn evenement_annuler(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<Json<Evenement>> {
    Ok(Json(
        s.ent
            .structure_calendrier_evenement_annuler(&acteur(&session), id, &b.motif)
            .await
            .map_err(map_db)?,
    ))
}

async fn evenement_retablir(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Evenement>> {
    Ok(Json(
        s.ent
            .structure_calendrier_evenement_retablir(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

// ───── Adoption du calendrier officiel ─────

#[derive(Debug, Deserialize)]
struct AdoptionBody {
    annee_id: Uuid,
    /// Défaut : aperçu (rien n'est écrit).
    #[serde(default = "vrai")]
    apercu: bool,
    #[serde(default)]
    accepter_differences: bool,
}

fn vrai() -> bool {
    true
}

async fn adopter(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<AdoptionBody>,
) -> Res<Json<RapportAdoption>> {
    Ok(Json(
        s.ent
            .structure_calendrier_adopter(
                &acteur(&session),
                b.annee_id,
                b.apercu,
                b.accepter_differences,
            )
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct ImportIcsBody {
    annee_id: Uuid,
    /// Contenu du fichier `.ics`.
    texte: String,
    #[serde(default = "vrai")]
    apercu: bool,
}

async fn importer_ics(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ImportIcsBody>,
) -> Res<Json<RapportImportIcs>> {
    Ok(Json(
        s.ent
            .structure_calendrier_importer_ics(&acteur(&session), b.annee_id, &b.texte, b.apercu)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct ModeleQuery {
    zone: Option<String>,
}

/// Modèle de saisie manuelle des vacances (préréglage documenté) : ne lit rien en base.
async fn modele(_session: EntSession, Query(q): Query<ModeleQuery>) -> Json<ModeleSaisie> {
    Json(modele_saisie(q.zone.as_deref()))
}

// ───── Jours ─────

#[derive(Debug, Deserialize)]
struct JourQuery {
    date: NaiveDate,
    site_id: Option<Uuid>,
    niveau_id: Option<Uuid>,
    classe_id: Option<Uuid>,
    groupe_id: Option<Uuid>,
}

impl JourQuery {
    fn cible(&self) -> Cible {
        Cible {
            site_id: self.site_id,
            niveau_id: self.niveau_id,
            classe_id: self.classe_id,
            groupe_id: self.groupe_id,
        }
    }
}

async fn jour(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<JourQuery>,
) -> Res<Json<Jour>> {
    Ok(Json(
        s.ent
            .structure_calendrier_jour(&acteur(&session), q.date, &q.cible())
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct JoursQuery {
    du: NaiveDate,
    au: NaiveDate,
    site_id: Option<Uuid>,
    niveau_id: Option<Uuid>,
    classe_id: Option<Uuid>,
    groupe_id: Option<Uuid>,
}

async fn jours(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<JoursQuery>,
) -> Res<Json<Vec<Jour>>> {
    let cible = Cible {
        site_id: q.site_id,
        niveau_id: q.niveau_id,
        classe_id: q.classe_id,
        groupe_id: q.groupe_id,
    };
    Ok(Json(
        s.ent
            .structure_calendrier_jours(&acteur(&session), q.du, q.au, &cible)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct DateQuery {
    date: NaiveDate,
}

async fn jour_service(
    State(s): State<AppState>,
    session: EntSession,
    Path(service): Path<String>,
    Query(q): Query<DateQuery>,
) -> Res<Json<JourService>> {
    Ok(Json(
        s.ent
            .structure_calendrier_jour_service(&acteur(&session), q.date, &service)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct ComparaisonQuery {
    annee_id: Uuid,
    reference_id: Uuid,
}

async fn comparaison(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<ComparaisonQuery>,
) -> Res<Json<Comparaison>> {
    Ok(Json(
        s.ent
            .structure_calendrier_comparer(&acteur(&session), q.annee_id, q.reference_id)
            .await
            .map_err(map_db)?,
    ))
}

// ───── Semaines A/B ─────

#[derive(Debug, Deserialize)]
struct AnneeQuery {
    annee_id: Uuid,
}

async fn semaines(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<AnneeQuery>,
) -> Res<Json<SemainesVue>> {
    Ok(Json(
        s.ent
            .structure_semaines(&acteur(&session), q.annee_id)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct RegleBody {
    annee_id: Uuid,
    #[serde(flatten)]
    regle: RegleSemaineSaisie,
}

async fn semaines_definir(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<RegleBody>,
) -> Res<Json<SemainesVue>> {
    Ok(Json(
        s.ent
            .structure_semaines_definir(&acteur(&session), b.annee_id, b.regle)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct ForcerBody {
    annee_id: Uuid,
    lundi: NaiveDate,
    /// Absent : semaine sans étiquette.
    etiquette: Option<String>,
    motif: String,
}

async fn semaine_forcer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ForcerBody>,
) -> Res<Json<SemainesVue>> {
    Ok(Json(
        s.ent
            .structure_semaine_forcer(
                &acteur(&session),
                b.annee_id,
                b.lundi,
                b.etiquette,
                &b.motif,
            )
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct LibererBody {
    annee_id: Uuid,
    lundi: NaiveDate,
}

async fn semaine_liberer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<LibererBody>,
) -> Res<Json<SemainesVue>> {
    Ok(Json(
        s.ent
            .structure_semaine_liberer(&acteur(&session), b.annee_id, b.lundi)
            .await
            .map_err(map_db)?,
    ))
}

// ───── Fermetures exceptionnelles ─────

#[derive(Debug, Deserialize)]
struct FermetureBody {
    /// Défaut : aperçu (rien n'est écrit, aucun message n'est émis).
    #[serde(default = "vrai")]
    apercu: bool,
    #[serde(flatten)]
    saisie: FermetureSaisie,
}

async fn fermeture_declarer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<FermetureBody>,
) -> Res<(StatusCode, Json<ResultatFermeture>)> {
    let r = s
        .ent
        .structure_fermeture_declarer(&acteur(&session), b.saisie, b.apercu)
        .await
        .map_err(map_db)?;
    let code = if r.ecrit {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((code, Json(r)))
}

async fn fermeture_modifier(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<FermetureModif>,
) -> Res<Json<ResultatFermeture>> {
    Ok(Json(
        s.ent
            .structure_fermeture_modifier(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct LeverBody {
    motif: String,
    a_partir_du: Option<NaiveDate>,
}

async fn fermeture_lever(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<LeverBody>,
) -> Res<Json<Evenement>> {
    Ok(Json(
        s.ent
            .structure_fermeture_lever(&acteur(&session), id, &b.motif, b.a_partir_du)
            .await
            .map_err(map_db)?,
    ))
}

async fn fermeture_historique(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<HistoriqueFermeture>>> {
    Ok(Json(
        s.ent
            .structure_fermeture_historique(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

#[cfg(test)]
mod tests_alignement_web {
    //! Garde : le JSON du serveur se lit avec les types partagés du frontend (`ent-types::structure_calendrier`),
    //! et le corps envoyé par le frontend se lit avec les types du serveur.
    use super::*;
    use chrono::Utc;
    use ent_db::structure_calendrier::{
        ApercuFermeture, Chevauchement, CibleEvenement, Difference, LigneAdoption, PontPossible,
        RegleSemaine, SemaineVue,
    };
    use ent_types::structure_calendrier as dto;

    fn d(m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, j).unwrap()
    }

    fn evenement() -> Evenement {
        Evenement {
            id: Uuid::nil(),
            annee_id: Uuid::nil(),
            type_evenement: "fermeture_exceptionnelle".into(),
            libelle: "Neige".into(),
            du: d(12, 1),
            au: d(12, 3),
            du_demi: Some("apres_midi".into()),
            au_demi: None,
            effet: "sans_cours".into(),
            origine: "manuelle".into(),
            ref_officiel_id: None,
            ref_version: None,
            publie_familles: true,
            publie_personnels: false,
            motif: Some("Alerte météo".into()),
            jour_reference: None,
            services_touches: vec!["cours".into(), "transports".into()],
            conditionnelle: true,
            levee_prevue_le: Some(Utc::now()),
            internes_presents: false,
            version: 2,
            annule_le: None,
            annule_motif: None,
            cree_le: Utc::now(),
            cibles: vec![CibleEvenement {
                site_id: Some(Uuid::nil()),
                ..Default::default()
            }],
        }
    }

    fn apercu() -> ApercuFermeture {
        ApercuFermeture {
            du: d(12, 1),
            au: d(12, 3),
            effet: "sans_cours".into(),
            services_touches: vec!["cours".into()],
            services_maintenus: vec!["internat".into()],
            jours_cours_touches: vec![d(12, 2)],
            chevauchements: vec![Chevauchement {
                id: Uuid::nil(),
                type_evenement: "examen".into(),
                libelle: "Brevet blanc".into(),
                du: d(12, 2),
                au: d(12, 2),
                effet: "informatif".into(),
            }],
            socles_a_prevenir: vec!["40", "41"],
            avertissements: vec!["Des internes sont présents.".into()],
            non_calculable: vec!["transports scolaires"],
            levee_prevue_le: None,
        }
    }

    #[test]
    fn evenement_du_serveur_lisible_par_le_frontend() {
        let r = ResultatEvenement {
            evenement: evenement(),
            chevauchements: vec![apercu().chevauchements[0].clone()],
        };
        let lu: dto::ResultatEvenementDto =
            serde_json::from_value(serde_json::to_value(&r).unwrap()).unwrap();
        let e = lu.evenement;
        assert_eq!(e.type_evenement, "fermeture_exceptionnelle");
        assert_eq!(e.du_demi.as_deref(), Some("apres_midi"));
        assert!(e.conditionnelle && e.levee_prevue_le.is_some());
        assert_eq!(e.services_touches, vec!["cours", "transports"]);
        assert_eq!(e.version, 2);
        assert!(e.cibles[0].site_id.is_some() && e.cibles[0].service.is_none());
        assert_eq!(lu.chevauchements[0].type_evenement, "examen");
    }

    #[test]
    fn fermeture_du_serveur_lisible_par_le_frontend() {
        let r = ResultatFermeture {
            apercu: apercu(),
            evenement: Some(evenement()),
            ecrit: true,
        };
        let lu: dto::ResultatFermetureDto =
            serde_json::from_value(serde_json::to_value(&r).unwrap()).unwrap();
        assert!(lu.ecrit && lu.evenement.is_some());
        assert_eq!(lu.apercu.socles_a_prevenir, vec!["40", "41"]);
        assert_eq!(lu.apercu.non_calculable, vec!["transports scolaires"]);
        assert_eq!(lu.apercu.jours_cours_touches, vec![d(12, 2)]);
        assert_eq!(lu.apercu.services_maintenus, vec!["internat"]);
        let h = HistoriqueFermeture {
            id: Uuid::nil(),
            changement: "declaree".into(),
            origine: "manuelle".into(),
            du: d(12, 1),
            au: d(12, 3),
            services_touches: vec!["cours".into()],
            levee_prevue_le: None,
            par: Some(Uuid::nil()),
            le: Utc::now(),
        };
        let lu: dto::HistoriqueFermetureDto =
            serde_json::from_value(serde_json::to_value(&h).unwrap()).unwrap();
        assert_eq!(lu.changement, "declaree");
    }

    #[test]
    fn adoption_du_serveur_lisible_par_le_frontend() {
        let ligne = LigneAdoption {
            type_evenement: "vacances".into(),
            libelle: "Toussaint".into(),
            du: d(10, 19),
            au: d(11, 2),
            origine: "officiel".into(),
        };
        let r = RapportAdoption {
            annee_id: Uuid::nil(),
            zone: Some("B".into()),
            officiel_disponible: true,
            ajoutes: vec![ligne.clone()],
            feries_ajoutes: vec![ligne],
            differences: vec![Difference {
                evenement_id: Uuid::nil(),
                libelle: "Noël".into(),
                du_actuel: d(12, 19),
                au_actuel: d(12, 31),
                du_officiel: d(12, 20),
                au_officiel: d(12, 31),
                version_officielle: "v2".into(),
            }],
            differences_acceptees: false,
            inchanges: 3,
            ponts_possibles: vec![PontPossible {
                ferie: d(5, 14),
                libelle_ferie: "Ascension".into(),
                pont: d(5, 15),
            }],
            avertissements: vec!["x".into()],
            ecrit: false,
        };
        let lu: dto::RapportAdoptionDto =
            serde_json::from_value(serde_json::to_value(&r).unwrap()).unwrap();
        assert!(lu.officiel_disponible && !lu.ecrit);
        assert_eq!(lu.ajoutes[0].type_evenement, "vacances");
        assert_eq!(lu.differences[0].version_officielle, "v2");
        assert_eq!(lu.inchanges, 3);
        assert_eq!(lu.ponts_possibles[0].pont, d(5, 15));
    }

    #[test]
    fn semaines_du_serveur_lisibles_par_le_frontend() {
        let v = SemainesVue {
            regle: Some(RegleSemaine {
                etiquettes: vec!["A".into(), "B".into()],
                mode: "alternance_continue".into(),
                premiere_semaine: d(9, 7),
            }),
            semaines: vec![SemaineVue {
                lundi: d(9, 7),
                etiquette: Some("A".into()),
                source: "force".into(),
                motif: Some("Examens".into()),
            }],
        };
        let lu: dto::SemainesDto =
            serde_json::from_value(serde_json::to_value(&v).unwrap()).unwrap();
        assert_eq!(lu.regle.unwrap().etiquettes, vec!["A", "B"]);
        assert_eq!(lu.semaines[0].source, "force");
    }

    #[test]
    fn corps_d_evenement_et_d_adoption_lisibles_par_le_serveur() {
        let s = dto::EvenementSaisieDto {
            annee_id: Uuid::nil(),
            type_evenement: "rattrapage".into(),
            libelle: "Samedi".into(),
            du: d(12, 5),
            au: d(12, 5),
            du_demi: None,
            au_demi: Some("matin".into()),
            effet: None,
            cibles: vec![dto::CibleEvenementDto {
                niveau_id: Some(Uuid::nil()),
                ..Default::default()
            }],
            publie_familles: true,
            publie_personnels: false,
            motif: None,
            jour_reference: Some("lun".into()),
        };
        let lu: EvenementSaisie =
            serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
        assert_eq!(lu.type_evenement, "rattrapage");
        assert_eq!(lu.jour_reference.as_deref(), Some("lun"));
        assert!(lu.effet.is_none() && lu.cibles[0].niveau_id.is_some());
        let m = dto::MotifDto {
            motif: "Erreur".into(),
        };
        let lu: MotifBody = serde_json::from_value(serde_json::to_value(&m).unwrap()).unwrap();
        assert_eq!(lu.motif, "Erreur");
        let a = dto::AdoptionDto {
            annee_id: Uuid::nil(),
            apercu: false,
            accepter_differences: true,
        };
        let lu: AdoptionBody = serde_json::from_value(serde_json::to_value(&a).unwrap()).unwrap();
        assert!(!lu.apercu && lu.accepter_differences);
    }

    #[test]
    fn corps_de_fermeture_lisibles_par_le_serveur() {
        let f = dto::FermetureSaisieDto {
            apercu: true,
            libelle: None,
            du: d(12, 1),
            au: d(12, 3),
            du_demi: None,
            au_demi: None,
            services_touches: Some(vec!["cours".into()]),
            internes_presents: true,
            cibles: vec![],
            motif: "Alerte météo".into(),
            publie_familles: true,
            publie_personnels: false,
        };
        let lu: FermetureBody = serde_json::from_value(serde_json::to_value(&f).unwrap()).unwrap();
        assert!(lu.apercu);
        assert_eq!(lu.saisie.services_touches, Some(vec!["cours".to_string()]));
        assert!(lu.saisie.internes_presents && !lu.saisie.conditionnelle);
        assert_eq!(lu.saisie.motif, "Alerte météo");
        let sans = dto::FermetureSaisieDto {
            services_touches: None,
            ..f
        };
        let lu: FermetureBody =
            serde_json::from_value(serde_json::to_value(&sans).unwrap()).unwrap();
        assert!(
            lu.saisie.services_touches.is_none(),
            "absent : tous les services"
        );
        let m = dto::FermetureModifDto {
            au: Some(d(12, 5)),
            motif: "Verglas".into(),
            version_attendue: Some(2),
        };
        let lu: FermetureModif = serde_json::from_value(serde_json::to_value(&m).unwrap()).unwrap();
        assert_eq!((lu.au, lu.version_attendue), (Some(d(12, 5)), Some(2)));
        let l = dto::LeverFermetureDto {
            motif: "Reprise".into(),
            a_partir_du: None,
        };
        let lu: LeverBody = serde_json::from_value(serde_json::to_value(&l).unwrap()).unwrap();
        assert!(lu.a_partir_du.is_none());
    }

    #[test]
    fn corps_de_semaines_lisibles_par_le_serveur() {
        let r = dto::RegleSemaineSaisieDto {
            annee_id: Uuid::nil(),
            etiquettes: vec!["A".into(), "B".into()],
            mode: "reprise_apres_vacances".into(),
            premiere_semaine: d(9, 7),
        };
        let lu: RegleBody = serde_json::from_value(serde_json::to_value(&r).unwrap()).unwrap();
        assert_eq!(lu.regle.mode, "reprise_apres_vacances");
        assert_eq!(lu.regle.premiere_semaine, d(9, 7));
        let f = dto::ForcerSemaineDto {
            annee_id: Uuid::nil(),
            lundi: d(9, 14),
            etiquette: None,
            motif: "Examens".into(),
        };
        let lu: ForcerBody = serde_json::from_value(serde_json::to_value(&f).unwrap()).unwrap();
        assert!(lu.etiquette.is_none());
        assert_eq!(lu.lundi, d(9, 14));
        let l = dto::LibererSemaineDto {
            annee_id: Uuid::nil(),
            lundi: d(9, 14),
        };
        let lu: LibererBody = serde_json::from_value(serde_json::to_value(&l).unwrap()).unwrap();
        assert_eq!(lu.lundi, d(9, 14));
    }

    #[test]
    fn listes_fermees_du_frontend_alignees_sur_le_serveur() {
        // Le modèle d'écran (`ent-web-app`) recopie ces listes pour les libellés : elles doivent rester identiques.
        assert_eq!(
            ent_db::structure_calendrier::TYPES_EVENEMENT,
            [
                "vacances",
                "ferie",
                "pont",
                "fermeture",
                "fermeture_exceptionnelle",
                "journee_banalisee",
                "journee_pedagogique",
                "rattrapage",
                "examen",
                "stage",
                "periode_entreprise",
                "rentree",
                "pre_rentree",
                "evenement",
            ]
        );
        assert_eq!(
            ent_db::structure_calendrier::EFFETS,
            [
                "sans_cours",
                "sans_eleves",
                "accueil_seulement",
                "cours_modifies",
                "informatif"
            ]
        );
        assert_eq!(
            ent_db::structure_calendrier::SERVICES_FERMETURE,
            [
                "cours",
                "accueil_eleves",
                "restauration",
                "internat",
                "transports",
                "administration"
            ]
        );
    }
}
