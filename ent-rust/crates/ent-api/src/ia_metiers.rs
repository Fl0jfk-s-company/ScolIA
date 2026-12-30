//! Routes de l'IA des métiers (`/ia/metiers`) : la liste des fonctions ouvertes à la personne, les choix (élève, boîte) et le lancement.
//! Personnel seulement. La porte de décision (`ia_decider`) est passée à chaque appel, puis le service du domaine juge à son tour.
//! Une lecture n'appelle aucun modèle. Une rédaction n'envoie au modèle que le texte saisi, par le point d'envoi unique.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use ent_db::ia_journal::{CapaciteJournal, DecisionJournal, EntreeJournal};
use ent_ia::{Metier, Mode, Profil, Refus};
use ent_types::ia::*;
use serde::Deserialize;

use crate::auth::EntSession;
use crate::ia::{refus_http, MENTION};
use crate::ia_envoi::{envoyer_au_modele, Demande, Issue};
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

/// Base de toutes les consignes de rédaction.
const CONSIGNE_BASE: &str = "Tu aides le personnel d'un établissement scolaire français. Écris en français clair et courtois. N'ajoute aucun \
fait, nom, date ni chiffre absent de la demande. Recopie tels quels les repères comme ELEVE_1 ou PROF_2. Réponds par le texte demandé seulement.";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/ia/metiers", get(lister))
        .route("/ia/metiers/{code}", axum::routing::post(lancer))
        .route("/ia/metiers/{code}/choix", get(choix))
}

fn inconnu(code: &str) -> Res<&'static Metier> {
    ent_ia::metier(code).ok_or((StatusCode::NOT_FOUND, "fonction inconnue".to_string()))
}

async fn ouvert(s: &AppState, se: &EntSession, m: &Metier) -> Res<Result<(), Refus>> {
    let d = s
        .ent
        .ia_decider(
            se.etablissement_id,
            se.user_id,
            &se.role,
            Profil::Personnel,
            m.code,
        )
        .await
        .map_err(map_db)?;
    Ok(d.and_then(|d| {
        if m.consigne.is_some() && d.mode != Mode::AvecModele {
            Err(Refus::ModeleIndisponible)
        } else {
            Ok(())
        }
    }))
}

async fn lister(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<MetierIaDto>>> {
    se.require_staff()?;
    let ouvertes: std::collections::HashSet<&str> = s
        .ent
        .ia_taches_etat(se.etablissement_id, se.user_id, &se.role, Profil::Personnel)
        .await
        .map_err(map_db)?
        .into_iter()
        .filter(|(_, _, ouverte)| *ouverte)
        .map(|(code, _, _)| code)
        .collect();
    let mut liste = Vec::new();
    for m in ent_ia::METIERS.iter().filter(|m| ouvertes.contains(m.code)) {
        if ouvert(&s, &se, m).await?.is_ok() {
            liste.push(MetierIaDto {
                code: m.code.into(),
                domaine: m.domaine.into(),
                libelle: m.libelle.into(),
                description: m.description.into(),
                cible: m.cible.code().into(),
                saisie: m.saisie.map(Into::into),
                avec_modele: m.consigne.is_some(),
            });
        }
    }
    Ok(Json(liste))
}

#[derive(Deserialize)]
struct Recherche {
    #[serde(default)]
    q: String,
}

async fn choix(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Query(r): Query<Recherche>,
) -> Res<Json<Vec<ChoixMetierIaDto>>> {
    se.require_staff()?;
    let m = inconnu(&code)?;
    ouvert(&s, &se, m).await?.map_err(refus_http)?;
    let l = s
        .ent
        .ia_metier_choix(se.etablissement_id, se.user_id, &se.role, m, &r.q)
        .await
        .map_err(map_db)?;
    Ok(Json(
        l.into_iter()
            .map(|c| ChoixMetierIaDto {
                id: c.id,
                libelle: c.libelle,
            })
            .collect(),
    ))
}

async fn tracer(s: &AppState, se: &EntSession, e: &EntreeJournal) -> Res<()> {
    s.ent
        .ia_tracer_entree(se.etablissement_id, e)
        .await
        .map(|_| ())
        .map_err(map_db)
}

async fn lancer(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(b): Json<DemandeMetierIaBody>,
) -> Res<Json<ReponseTacheIaDto>> {
    se.require_staff()?;
    let m = inconnu(&code)?;
    if let Err(r) = ouvert(&s, &se, m).await? {
        let decision = match r {
            Refus::IaDesactivee => DecisionJournal::Coupe,
            Refus::ModeleIndisponible => DecisionJournal::Indisponible,
            _ => DecisionJournal::RefuseDroit,
        };
        tracer(
            &s,
            &se,
            &EntreeJournal::simple(se.user_id, Profil::Personnel, m.code, decision),
        )
        .await?;
        return Err(refus_http(r));
    }
    let saisie = b.texte.trim();
    if m.saisie.is_some() && saisie.is_empty() {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Le texte est vide.".into(),
        ));
    }
    if saisie.chars().count() > TEXTE_IA_MAX {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("Le texte est trop long ({TEXTE_IA_MAX} caractères au plus)."),
        ));
    }
    let reponse = |mode: &str, texte: String| {
        Json(ReponseTacheIaDto {
            tache: m.code.to_string(),
            mode: mode.to_string(),
            texte,
            mention: MENTION.to_string(),
            journal_id: None,
        })
    };

    if let Some(consigne) = m.consigne {
        let consigne = format!("{CONSIGNE_BASE} {consigne}");
        let demande = Demande {
            tache: m.code,
            consigne: &consigne,
            historique: &[],
            extraits: &[],
            demande: saisie,
        };
        return match envoyer_au_modele(&s, &se, &demande).await? {
            Issue::Texte(t, _) if m.code == "absences.message_familles" && donne_un_motif(&t) => Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                "La proposition donnait la raison d'une absence : elle n'est pas montrée. Reformulez sans motif.".into(),
            )),
            Issue::Texte(t, journal) => {
                let mut r = reponse("avec_modele", t);
                r.journal_id = Some(journal);
                Ok(r)
            }
            Issue::Indisponible => Err(refus_http(Refus::ModeleIndisponible)),
            Issue::Refus(msg) => Err((StatusCode::UNPROCESSABLE_ENTITY, msg.to_string())),
        };
    }

    let vue = s
        .ent
        .ia_metier_vue(
            se.etablissement_id,
            se.user_id,
            &se.role,
            m,
            b.cible,
            saisie,
        )
        .await
        .map_err(map_db)?;
    let decision = if vue.hors_ia {
        DecisionJournal::HorsIa
    } else {
        DecisionJournal::Autorise
    };
    let mut e = EntreeJournal::simple(se.user_id, Profil::Personnel, m.code, decision);
    e.capacites = vec![CapaciteJournal {
        capacite_id: m.code,
        decision,
        nb_resultats: vue.lignes,
        cible: b.cible.map(|id| {
            (
                if m.cible == ent_ia::CibleMetier::Eleve {
                    "eleve"
                } else {
                    "boite"
                },
                id,
            )
        }),
    }];
    if let Some(c) = ent_ia::capacite(m.code) {
        e.donnees = vec![(c.sensibilite, vue.lignes)];
    }
    tracer(&s, &se, &e).await?;
    Ok(reponse("sans_modele", vue.texte))
}

/// Un message aux familles ne dit jamais pourquoi un personnel est absent : contrôle fixe, en plus de la consigne.
fn donne_un_motif(texte: &str) -> bool {
    const MOTIFS: [&str; 7] = [
        "malad", "congé", "conge", "décès", "deces", "grève", "greve",
    ];
    ent_ia::parle_de_sante(texte)
        || texte
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .any(|mot| MOTIFS.iter().any(|m| mot.starts_with(m)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn un_motif_d_absence_est_repere() {
        for t in [
            "Mme X est malade.",
            "En raison d'une grève",
            "pour cause de décès",
            "Professeur en congé",
        ] {
            assert!(super::donne_un_motif(t), "{t}");
        }
        assert!(!super::donne_un_motif(
            "Le cours de mathématiques de jeudi ne sera pas assuré."
        ));
    }
}
