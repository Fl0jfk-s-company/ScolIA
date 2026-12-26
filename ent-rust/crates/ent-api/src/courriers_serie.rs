//! Courriers en série : préparer une classe ou une liste, produire un PDF par élève et un PDF groupé, puis déposer
//! dans l'espace documents des familles **après** confirmation de la personne. Le serveur recompose toujours les PDF :
//! il ne reçoit jamais un fichier du navigateur.

use std::collections::BTreeMap;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::post;
use axum::{Json, Router};
use base64::Engine as _;
use ent_courriers::{Domaine, Modele};
use ent_db::courriers::CibleCourrier;
use ent_db::courriers_serie::{courrier_deposable, courrier_sensible, EleveSerie, SERIE_MAX};
use ent_db::Acteur;
use ent_pdf::{rendre_document, rendre_documents};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::courriers::{composer_un, connu, meta, sans_cache, Demande};
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/courriers/{code}/serie/preparer", post(preparer))
        .route("/courriers/{code}/serie/pdf", post(pdf))
        .route("/courriers/{code}/serie/deposer", post(deposer))
}

fn acteur(se: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    }
}

#[derive(Deserialize)]
struct Selection {
    #[serde(default)]
    classe: Option<String>,
    #[serde(default)]
    eleve_ids: Vec<Uuid>,
    du: Option<chrono::NaiveDate>,
    au: Option<chrono::NaiveDate>,
}

#[derive(Serialize)]
struct Apercu {
    sensible: bool,
    /// Faux : document destiné à une autorité ou à un tiers, à garder en PDF.
    deposable: bool,
    eleves: Vec<LigneApercu>,
}

#[derive(Serialize)]
struct LigneApercu {
    #[serde(flatten)]
    eleve: EleveSerie,
    champs: BTreeMap<String, String>,
    /// Libellés des champs obligatoires encore vides.
    manquants: Vec<String>,
}

async fn preparer(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(sel): Json<Selection>,
) -> Res<Response> {
    let m = connu(&code)?;
    let liste = s
        .ent
        .courrier_serie_eleves(&acteur(&se), m, sel.classe.as_deref(), &sel.eleve_ids)
        .await
        .map_err(map_db)?;
    let mut eleves = Vec::with_capacity(liste.len());
    for e in liste {
        let cible = CibleCourrier {
            eleve_id: Some(e.eleve_id),
            du: sel.du,
            au: sel.au,
            ..CibleCourrier::default()
        };
        let p = s
            .ent
            .courrier_preparer_for_actor(se.etablissement_id, se.user_id, &se.role, m, &cible)
            .await
            .map_err(map_db)?;
        let manquants = m
            .champs
            .iter()
            .filter(|c| c.requis && !p.champs.contains_key(c.cle))
            .map(|c| c.libelle.to_string())
            .collect();
        eleves.push(LigneApercu {
            eleve: e,
            champs: p.champs,
            manquants,
        });
    }
    Ok(sans_cache(Json(Apercu {
        sensible: courrier_sensible(m),
        deposable: courrier_deposable(m),
        eleves,
    })))
}

#[derive(Deserialize)]
struct Lot {
    du: Option<chrono::NaiveDate>,
    au: Option<chrono::NaiveDate>,
    /// Valeurs communes à tout le lot.
    #[serde(default)]
    champs: BTreeMap<String, String>,
    eleves: Vec<Cas>,
    /// Dépôt seulement : la personne a relu et valide l'envoi.
    #[serde(default)]
    confirme: bool,
    #[serde(default)]
    sensible_confirme: bool,
}

#[derive(Deserialize)]
struct Cas {
    eleve_id: Uuid,
    /// Correction à la main de ce cas : l'emporte sur la valeur commune.
    #[serde(default)]
    champs: BTreeMap<String, String>,
}

#[derive(Serialize)]
struct Ecarte {
    eleve_id: Uuid,
    nom: String,
    motif: String,
}

impl Lot {
    fn demande(&self, cas: &Cas, destinataire: Option<Uuid>) -> Demande {
        let mut champs = self.champs.clone();
        // Une valeur commune vide n'efface pas ce que l'ENT a rempli pour l'élève.
        champs.retain(|_, v| !v.trim().is_empty());
        champs.extend(cas.champs.clone());
        Demande {
            cible: CibleCourrier {
                eleve_id: Some(cas.eleve_id),
                destinataire_id: destinataire,
                du: self.du,
                au: self.au,
                ..CibleCourrier::default()
            },
            champs,
            tables: BTreeMap::new(),
            destinataire: None,
        }
    }
}

/// Les élèves du lot que l'acteur peut traiter, dans l'ordre de la liste de classe.
async fn eleves_du_lot<'a>(
    s: &AppState,
    se: &EntSession,
    m: &'static Modele,
    lot: &'a Lot,
) -> Res<Vec<(EleveSerie, &'a Cas)>> {
    if lot.eleves.is_empty() || lot.eleves.len() > SERIE_MAX {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "choisissez de 1 à 200 élèves".into(),
        ));
    }
    let ids: Vec<Uuid> = lot.eleves.iter().map(|c| c.eleve_id).collect();
    let visibles = s
        .ent
        .courrier_serie_eleves(&acteur(se), m, None, &ids)
        .await
        .map_err(map_db)?;
    Ok(visibles
        .into_iter()
        .filter_map(|e| {
            lot.eleves
                .iter()
                .find(|c| c.eleve_id == e.eleve_id)
                .map(|c| (e, c))
        })
        .collect())
}

fn nom_de(e: &EleveSerie) -> String {
    format!("{} {}", e.nom.to_uppercase(), e.prenom)
}

#[derive(Serialize)]
struct Produit {
    documents: Vec<Fichier>,
    /// Tous les documents à la suite, pour l'impression.
    groupe_base64: Option<String>,
    ecartes: Vec<Ecarte>,
}

#[derive(Serialize)]
struct Fichier {
    eleve_id: Uuid,
    nom: String,
    pdf_base64: String,
}

fn b64(o: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(o)
}

async fn pdf(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(lot): Json<Lot>,
) -> Res<Response> {
    let m = connu(&code)?;
    let eleves = eleves_du_lot(&s, &se, m, &lot).await?;
    let habillage = s
        .ent
        .habillage_documents(se.etablissement_id)
        .await
        .map_err(map_db)?;
    let (mut documents, mut contenus, mut ecartes) = (Vec::new(), Vec::new(), Vec::new());
    let mut etablissement = String::new();
    for (e, cas) in eleves {
        // Un courrier d'argent cite les pièces d'un seul payeur : chaque payeur a son exemplaire, à relire avant le dépôt.
        // Les autres documents ne changent que d'adresse : un seul exemplaire à imprimer.
        let mut exemplaires: Vec<(Option<Uuid>, String)> =
            if m.domaine == Domaine::Finances && courrier_deposable(m) {
                s.ent
                    .courrier_destinataires_depot(&acteur(&se), m, e.eleve_id)
                    .await
                    .map_err(map_db)?
                    .into_iter()
                    .map(|d| (d.personne_id, d.nom.unwrap_or_default()))
                    .collect()
            } else {
                Vec::new()
            };
        // Même avec un seul payeur, l'exemplaire relu est le sien : celui qui sera déposé.
        if exemplaires.is_empty() {
            exemplaires = vec![(None, String::new())];
        }
        let plusieurs = exemplaires.len() > 1;
        for (dest, qui) in exemplaires {
            let nom = if !plusieurs || qui.is_empty() {
                nom_de(&e)
            } else {
                format!("{} ({qui})", nom_de(&e))
            };
            match composer_un(&s, &se, m, lot.demande(cas, dest)).await {
                Ok((contenu, etab)) => {
                    documents.push(Fichier {
                        eleve_id: e.eleve_id,
                        nom: format!("{}-{}.pdf", m.code, nom.replace(' ', "-")),
                        pdf_base64: b64(&rendre_document(
                            meta(m, etab.clone()),
                            &habillage,
                            &contenu,
                        )),
                    });
                    contenus.push(contenu);
                    etablissement = etab;
                }
                // Un champ manquant n'arrête pas le lot : l'élève est signalé, à corriger.
                Err((StatusCode::UNPROCESSABLE_ENTITY | StatusCode::NOT_FOUND, motif)) => ecartes
                    .push(Ecarte {
                        eleve_id: e.eleve_id,
                        nom,
                        motif,
                    }),
                Err(autre) => return Err(autre),
            }
        }
    }
    let groupe_base64 = (!contenus.is_empty()).then(|| {
        b64(&rendre_documents(
            meta(m, etablissement),
            &habillage,
            &contenus,
        ))
    });
    Ok(sans_cache(Json(Produit {
        documents,
        groupe_base64,
        ecartes,
    })))
}

#[derive(Serialize, Default)]
struct Depot {
    deposes: usize,
    /// Déjà reçus aujourd'hui : rien n'est doublé.
    deja: usize,
    ecartes: Vec<Ecarte>,
}

async fn deposer(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(lot): Json<Lot>,
) -> Res<Response> {
    let m = connu(&code)?;
    if !lot.confirme {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "relisez puis confirmez le dépôt aux familles".into(),
        ));
    }
    if courrier_sensible(m) && !lot.sensible_confirme {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "document sensible : confirmez expressément son dépôt".into(),
        ));
    }
    let a = acteur(&se);
    let eleves = eleves_du_lot(&s, &se, m, &lot).await?;
    let habillage = s
        .ent
        .habillage_documents(se.etablissement_id)
        .await
        .map_err(map_db)?;
    let moteur = crate::moteur_documents::MoteurDocuments::depuis_env();
    let mut bilan = Depot::default();
    for (e, cas) in eleves {
        let destinataires = s
            .ent
            .courrier_destinataires_depot(&a, m, e.eleve_id)
            .await
            .map_err(map_db)?;
        if destinataires.is_empty() {
            bilan.ecartes.push(Ecarte {
                eleve_id: e.eleve_id,
                nom: nom_de(&e),
                motif: "personne à qui le déposer".into(),
            });
        }
        for dest in destinataires {
            let qui = dest.nom.clone().unwrap_or_default();
            let mut ecarte = |motif: String| {
                bilan.ecartes.push(Ecarte {
                    eleve_id: e.eleve_id,
                    nom: format!("{} ({qui})", nom_de(&e)),
                    motif,
                })
            };
            if !dest.au_coffre {
                ecarte("pas de compte : à remettre sur papier".into());
                continue;
            }
            // Un exemplaire par destinataire : il n'y lit que sa propre adresse et ses propres pièces.
            let (contenu, etab) =
                match composer_un(&s, &se, m, lot.demande(cas, dest.personne_id)).await {
                    Ok(x) => x,
                    Err((StatusCode::UNPROCESSABLE_ENTITY | StatusCode::NOT_FOUND, motif)) => {
                        ecarte(motif);
                        continue;
                    }
                    Err(autre) => return Err(autre),
                };
            let octets = rendre_document(meta(m, etab), &habillage, &contenu);
            let titre = format!("{} — {}", m.titre, nom_de(&e));
            if s.ent
                .courrier_deposer(&a, m, e.eleve_id, &titre, dest, octets, &moteur.moteur())
                .await
                .map_err(map_db)?
            {
                bilan.deposes += 1;
            } else {
                bilan.deja += 1;
            }
        }
    }
    Ok(sans_cache(Json(bilan)))
}
