//! Impression du trombinoscope, des cartes d'élève, des fiches d'urgence et des masques de boîtes à téléphones. Les droits sont décidés par `ent-db` ; les
//! réponses portent des noms, des visages et des consignes de santé : jamais gardées en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use base64::Engine as _;
use ent_db::sante_s2c::FicheUrgenceV2;
use ent_pdf::{
    rendre_cartes, rendre_document, rendre_trombinoscope, Bloc, CarteEleve, Contenu, Gabarit, Meta,
    Portrait,
};
use ent_types::masques::{MasqueApercuDto, MasqueClasseDto};
use serde::{Deserialize, Serialize};

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/courriers/imprimes/trombinoscope/{classe}",
            get(trombinoscope),
        )
        .route("/courriers/imprimes/fiches-urgence/{classe}", get(fiches))
        .route("/courriers/imprimes/cartes/{classe}", get(cartes))
        .route("/courriers/imprimes/masques", get(masques))
        .route("/courriers/imprimes/masques/apercu", get(masques_apercu))
}

#[derive(Serialize)]
struct Imprime {
    nom: String,
    pdf_base64: String,
    /// Élèves laissés hors du document faute de droit de lecture.
    ecartes: usize,
}

fn imprime(nom: &str, octets: Vec<u8>, ecartes: usize) -> Response {
    (
        [(header::CACHE_CONTROL, "no-store")],
        Json(Imprime {
            nom: format!("{nom}.pdf"),
            pdf_base64: base64::engine::general_purpose::STANDARD.encode(octets),
            ecartes,
        }),
    )
        .into_response()
}

fn borner(classe: &str) -> Res<()> {
    if classe.trim().is_empty() || classe.chars().count() > 40 {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "classe invalide".into()));
    }
    Ok(())
}

async fn trombinoscope(
    State(s): State<AppState>,
    se: EntSession,
    Path(classe): Path<String>,
) -> Res<Response> {
    borner(&classe)?;
    let liste = s
        .ent
        .trombinoscope_imprime_for_actor(se.etablissement_id, se.user_id, &se.role, &classe)
        .await
        .map_err(map_db)?;
    if liste.is_empty() {
        return Err((
            StatusCode::NOT_FOUND,
            "aucun élève dans cette classe".into(),
        ));
    }
    let habillage = s
        .ent
        .habillage_documents(se.etablissement_id)
        .await
        .map_err(map_db)?;
    let portraits: Vec<Portrait> = liste
        .into_iter()
        .map(|e| Portrait {
            nom: format!("{} {}", e.nom.to_uppercase(), e.prenom),
            photo: e.photo,
        })
        .collect();
    let octets = rendre_trombinoscope(
        Meta {
            titre: "Trombinoscope".into(),
            auteur: habillage.etablissement.clone(),
            creation: None,
        },
        &habillage,
        &format!("Trombinoscope, classe {classe} (diffusion interne)"),
        &portraits,
    );
    Ok(imprime("trombinoscope", octets, 0))
}

#[derive(Deserialize)]
struct Filtre {
    /// Début du nom : réimprimer une carte sans refaire la classe.
    nom: Option<String>,
}

async fn cartes(
    State(s): State<AppState>,
    se: EntSession,
    Path(classe): Path<String>,
    Query(f): Query<Filtre>,
) -> Res<Response> {
    borner(&classe)?;
    let (annee, liste) = s
        .ent
        .cartes_eleves_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &classe,
            f.nom.as_deref(),
        )
        .await
        .map_err(map_db)?;
    if liste.is_empty() {
        return Err((
            StatusCode::NOT_FOUND,
            "aucun élève ne correspond dans cette classe".into(),
        ));
    }
    let habillage = s
        .ent
        .habillage_documents(se.etablissement_id)
        .await
        .map_err(map_db)?;
    let cartes: Vec<CarteEleve> = liste
        .into_iter()
        .map(|c| CarteEleve {
            nom: c.nom,
            prenom: c.prenom,
            naissance: c.naissance.map(|d| d.format("%d/%m/%Y").to_string()),
            classe: c.classe,
            photo: c.photo,
            badge: c.badge,
        })
        .collect();
    let octets = rendre_cartes(
        Meta {
            titre: "Cartes d'élève".into(),
            auteur: habillage.etablissement.clone(),
            creation: None,
        },
        &habillage,
        &annee,
        &cartes,
    );
    Ok(imprime("cartes-eleves", octets, 0))
}

#[derive(Deserialize)]
struct Contexte {
    contexte: String,
}

/// Le contenu d'une fiche : ce que la lecture autorisée a renvoyé, rien de plus.
fn blocs(f: &FicheUrgenceV2) -> Vec<Bloc> {
    let mut b = vec![Bloc::SousTitre(format!(
        "{} {}{}{}",
        f.nom.to_uppercase(),
        f.prenom,
        f.classe
            .as_deref()
            .map(|c| format!(", {c}"))
            .unwrap_or_default(),
        f.date_naissance
            .map(|d| format!(", né(e) le {}", d.format("%d/%m/%Y")))
            .unwrap_or_default(),
    ))];
    b.push(Bloc::Encadre(f.consigne_generale.to_string()));
    for t in [f.conduite_a_tenir, f.consigne_direction, f.soins_suspendus]
        .into_iter()
        .flatten()
    {
        b.push(Bloc::Encadre(t.to_string()));
    }
    b.push(Bloc::SousTitre("À respecter".into()));
    b.push(if f.consignes.is_empty() {
        Bloc::Paragraphe("Aucune consigne enregistrée pour ce contexte.".into())
    } else {
        Bloc::Liste(f.consignes.iter().map(|c| c.libelle.to_string()).collect())
    });
    if !f.trousses.is_empty() {
        b.push(Bloc::SousTitre("Trousses".into()));
        b.push(Bloc::Liste(
            f.trousses
                .iter()
                .map(|t| {
                    if t.portee_par_eleve {
                        "Portée par l'élève".to_string()
                    } else {
                        t.lieu.clone()
                    }
                })
                .collect(),
        ));
    }
    b.push(Bloc::SousTitre("Personnes à joindre".into()));
    b.push(if f.joignables.is_empty() {
        Bloc::Paragraphe("Aucune personne enregistrée : prévenir la direction.".into())
    } else {
        Bloc::Liste(
            f.joignables
                .iter()
                .map(|j| {
                    let tel: Vec<&str> = [j.telephone.as_deref(), j.telephone_2.as_deref()]
                        .into_iter()
                        .flatten()
                        .filter(|t| !t.is_empty())
                        .collect();
                    format!(
                        "{} ({}) {}{}",
                        j.nom,
                        j.relation,
                        tel.join(" / "),
                        if j.peut_recuperer {
                            ", peut récupérer l'élève"
                        } else {
                            ""
                        }
                    )
                })
                .collect(),
        )
    });
    if !f.adultes_formes.is_empty() {
        b.push(Bloc::Paragraphe(format!(
            "Adultes formés aux gestes : {}.",
            f.adultes_formes.join(", ")
        )));
    }
    b.push(Bloc::Paragraphe(
        f.numeros
            .iter()
            .map(|n| format!("{} {}", n.numero, n.libelle))
            .collect::<Vec<_>>()
            .join(" · "),
    ));
    b.push(Bloc::Paragraphe(f.filigrane.clone()));
    b
}

async fn fiches(
    State(s): State<AppState>,
    se: EntSession,
    Path(classe): Path<String>,
    Query(c): Query<Contexte>,
) -> Res<Response> {
    borner(&classe)?;
    let (fiches, ecartes) = s
        .ent
        .fiches_urgence_classe_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &classe,
            &c.contexte,
        )
        .await
        .map_err(map_db)?;
    if fiches.is_empty() {
        return Err((
            StatusCode::NOT_FOUND,
            "aucun élève dans cette classe".into(),
        ));
    }
    let habillage = s
        .ent
        .habillage_documents(se.etablissement_id)
        .await
        .map_err(map_db)?;
    let mut corps = Vec::new();
    for (i, f) in fiches.iter().enumerate() {
        if i > 0 {
            corps.push(Bloc::SautDePage);
        }
        corps.extend(blocs(f));
    }
    let octets = rendre_document(
        Meta {
            titre: "Fiches d'urgence".into(),
            auteur: habillage.etablissement.clone(),
            creation: None,
        },
        &habillage,
        &Contenu {
            gabarit: Gabarit::Liste,
            titre: "Fiches d'urgence, document confidentiel".into(),
            blocs: corps,
            ..Contenu::default()
        },
    );
    Ok(imprime("fiches-urgence", octets, ecartes))
}

#[derive(Deserialize)]
struct ChoixMasques {
    /// Classes séparées par des virgules ; vide = toutes.
    #[serde(default)]
    classes: String,
    /// Feuilles 3 et 4 (second bac) pour les classes qui dépassent la capacité.
    #[serde(default)]
    second_bac: bool,
}

/// Les classes préparées, le rendu et la mention datée.
async fn masques_rendus(
    s: &AppState,
    se: &EntSession,
    c: &ChoixMasques,
) -> Res<(
    ent_db::courriers_imprimes::MasquesPrepares,
    ent_pdf::RenduMasques,
)> {
    if c.classes.len() > 4000 {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "liste de classes trop longue".into(),
        ));
    }
    let classes: Vec<String> = c.classes.split(',').map(str::to_string).collect();
    let p = s
        .ent
        .masques_telephones_for_actor(se.etablissement_id, se.user_id, &se.role, &classes)
        .await
        .map_err(map_db)?;
    let a_imprimer: Vec<ent_pdf::ClasseMasque> = p
        .classes
        .iter()
        .map(|x| ent_pdf::ClasseMasque {
            classe: x.classe.clone(),
            eleves: x.eleves.clone(),
            second_bac: c.second_bac,
        })
        .collect();
    let rendu = ent_pdf::rendre_masques(
        Meta {
            titre: "Masques des boîtes à téléphones".into(),
            auteur: "ScolIA".into(),
            creation: None,
        },
        &p.modele,
        &a_imprimer,
        &format!("Édité le {}", p.jour.format("%d/%m/%Y")),
    )
    .map_err(|m| (StatusCode::UNPROCESSABLE_ENTITY, m.to_string()))?;
    Ok((p, rendu))
}

async fn masques_apercu(
    State(s): State<AppState>,
    se: EntSession,
    Query(c): Query<ChoixMasques>,
) -> Res<Response> {
    let (p, rendu) = masques_rendus(&s, &se, &c).await?;
    let capacite = p.modele.capacite();
    let classes = p
        .classes
        .iter()
        .map(|x| MasqueClasseDto {
            classe: x.classe.clone(),
            effectif: x.eleves.len() as u32,
            vides: capacite.saturating_sub(x.eleves.len()) as u32,
            sans_encoche: x
                .eleves
                .iter()
                .skip(capacite)
                .flatten()
                .map(|(n, pr)| format!("{n} {pr}"))
                .collect(),
            retouches: rendu
                .retouches
                .iter()
                .filter(|r| r.0 == x.classe)
                .map(|r| r.1.clone())
                .collect(),
            non_nommes: x.non_nommes as u32,
        })
        .collect();
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(MasqueApercuDto {
            capacite: capacite as u32,
            classes,
        }),
    )
        .into_response())
}

async fn masques(
    State(s): State<AppState>,
    se: EntSession,
    Query(c): Query<ChoixMasques>,
) -> Res<Response> {
    let (p, rendu) = masques_rendus(&s, &se, &c).await?;
    if rendu.pages == 0 {
        return Err((StatusCode::NOT_FOUND, "aucun élève dans ces classes".into()));
    }
    let imprimees: Vec<String> = p
        .classes
        .iter()
        .filter(|x| !x.eleves.is_empty())
        .map(|x| x.classe.clone())
        .collect();
    s.ent
        .tracer_masques_imprimes(se.etablissement_id, se.user_id, &se.role, &imprimees)
        .await
        .map_err(map_db)?;
    Ok(imprime("masques-telephones", rendu.octets, 0))
}
