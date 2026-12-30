//! Routes du lot T9 du socle 10 : abonnements iCal à jeton (EDT-116, D14).
//!
//! Une seule route est publique : `GET /edt/abonnements/flux/{jeton}` (un logiciel d'agenda n'envoie ni cookie ni jeton d'API).
//! Le jeton (244 bits, haché en base, révocable, expirant) tient lieu de session ; les droits du compte abonné sont relus à chaque
//! lecture. Jeton inconnu, révoqué, expiré, mal formé ou droits retirés : 404 identique.

use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use ent_db::edt_abonnements::{Abonnement, AbonnementCree, FluxEdt};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::ical::{ical_escape, push_folded};
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/edt/abonnements", get(lister).post(creer))
        .route("/edt/abonnements/{id}", delete(revoquer))
        .route("/edt/abonnements/flux/{jeton}", get(flux))
}

#[derive(Debug, Deserialize)]
struct CreerBody {
    #[serde(default)]
    eleve_id: Option<Uuid>,
}

async fn lister(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<Abonnement>>> {
    Ok(Json(
        s.ent
            .edt_abonnements(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<CreerBody>,
) -> Res<(StatusCode, Json<AbonnementCree>)> {
    Ok((
        StatusCode::CREATED,
        Json(
            s.ent
                .edt_abonnement_creer(&acteur(&session), b.eleve_id)
                .await
                .map_err(map_db)?,
        ),
    ))
}

async fn revoquer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .edt_abonnement_revoquer(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Réponse non mise en cache (une révocation doit cesser aussitôt) et jamais indexable.
async fn flux(State(s): State<AppState>, Path(jeton): Path<String>) -> Response {
    match s.ent.edt_flux_par_jeton(&jeton).await {
        Ok(f) => {
            let mut r = rendre(&f, Utc::now()).into_response();
            let h = r.headers_mut();
            h.insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/calendar; charset=utf-8"),
            );
            h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            h.insert("x-robots-tag", HeaderValue::from_static("noindex"));
            r
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// VCALENDAR : instants en UTC (calculés par la base dans le fuseau du site, heure d'été comprise), fuseau en `X-WR-TIMEZONE`,
/// `UID` stable, `STATUS:CANCELLED` pour une séance annulée, `SEQUENCE` > 0 pour une séance modifiée. Lignes pliées à 75 octets.
pub fn rendre(f: &FluxEdt, maintenant: DateTime<Utc>) -> String {
    let mut buf = String::with_capacity(f.evenements.len() * 280 + 400);
    push_folded(&mut buf, "BEGIN:VCALENDAR");
    push_folded(&mut buf, "VERSION:2.0");
    push_folded(&mut buf, "PRODID:-//ScolIA//ENT Emploi du temps//FR");
    push_folded(&mut buf, "CALSCALE:GREGORIAN");
    push_folded(&mut buf, "METHOD:PUBLISH");
    push_folded(&mut buf, &format!("X-WR-CALNAME:{}", ical_escape(&f.nom)));
    push_folded(
        &mut buf,
        &format!("X-WR-TIMEZONE:{}", ical_escape(&f.fuseau)),
    );
    let stamp = maintenant.format("%Y%m%dT%H%M%SZ").to_string();
    for e in &f.evenements {
        push_folded(&mut buf, "BEGIN:VEVENT");
        push_folded(&mut buf, &format!("UID:{}", e.uid));
        push_folded(&mut buf, &format!("DTSTAMP:{stamp}"));
        push_folded(
            &mut buf,
            &format!("DTSTART:{}Z", e.debut_utc.format("%Y%m%dT%H%M%S")),
        );
        push_folded(
            &mut buf,
            &format!("DTEND:{}Z", e.fin_utc.format("%Y%m%dT%H%M%S")),
        );
        push_folded(&mut buf, &format!("SUMMARY:{}", ical_escape(&e.resume)));
        if let Some(l) = &e.lieu {
            push_folded(&mut buf, &format!("LOCATION:{}", ical_escape(l)));
        }
        push_folded(&mut buf, &format!("SEQUENCE:{}", e.sequence));
        push_folded(
            &mut buf,
            if e.annule {
                "STATUS:CANCELLED"
            } else {
                "STATUS:CONFIRMED"
            },
        );
        push_folded(&mut buf, "END:VEVENT");
    }
    push_folded(&mut buf, "END:VCALENDAR");
    buf
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use ent_db::edt_abonnements::EvenementEdt;

    fn ev(resume: &str, annule: bool) -> EvenementEdt {
        let d = NaiveDate::from_ymd_opt(2026, 10, 26).unwrap();
        EvenementEdt {
            uid: "u-20261026@scolia-edt".into(),
            debut_utc: d.and_hms_opt(7, 0, 0).unwrap(),
            fin_utc: d.and_hms_opt(8, 0, 0).unwrap(),
            resume: resume.into(),
            lieu: Some("B12".into()),
            annule,
            sequence: u32::from(annule),
        }
    }

    #[test]
    fn rendu_minimise_annule_et_plie() {
        let longue = format!("{} ; très long, ", "Mathématiques".repeat(8));
        let f = FluxEdt {
            nom: "Agenda".into(),
            fuseau: "Indian/Reunion".into(),
            evenements: vec![ev("Maths (4B)", false), ev(&longue, true)],
        };
        let ics = rendre(&f, Utc::now());
        assert!(ics.contains("DTSTART:20261026T070000Z\r\n"));
        assert!(ics.contains("X-WR-TIMEZONE:Indian/Reunion\r\n"));
        assert!(ics.contains("STATUS:CANCELLED\r\n") && ics.contains("STATUS:CONFIRMED\r\n"));
        assert!(ics.contains("SEQUENCE:1\r\n") && ics.contains("LOCATION:B12\r\n"));
        assert_eq!(ics.matches("BEGIN:VEVENT").count(), 2);
        assert!(ics.ends_with("END:VCALENDAR\r\n"));
        // Aucune ligne au-delà de 75 octets (hors continuation d'un octet de tête).
        assert!(
            ics.split("\r\n").all(|l| l.len() <= 76),
            "ligne trop longue"
        );
        assert!(!ics.contains("TZID=Europe/Paris"));
    }
}
