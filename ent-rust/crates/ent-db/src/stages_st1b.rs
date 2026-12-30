//! Socle 39 (stages), lot ST1 (b) : le **dossier de stage** (élève, dispositif, période, organisme,
//! site, tuteur, signataire, référent, dates), ses horaires, ses activités, ses exigences calculées,
//! ses contrôles réglementaires et son journal (`docs/socles/39_STAGES.md` §8.1, §12.3, §12.4, §19.7).
//!
//! * **Droits D-017** : écriture avec `stages.preparer` ; lecture avec `stages.lire`, `stages.preparer`
//!   ou une action de gestion des stages. Cloisonnement par établissement (RLS + 404 uniforme).
//! * **Une transaction** par commande : le fait, la version, le journal (`ent_stage_fait`, ajout seul)
//!   et l'événement `stages.*` (identifiants, codes et dates seulement : ni nom ni horaire détaillé).
//! * **Le serveur seul change l'état** (R-SG3) ; le verrou optimiste porte la `version` lue.
//! * Les **exigences** et les **contrôles** sont des projections recalculées à chaque lecture, jamais
//!   stockées : la règle ne peut pas diverger de la donnée. L'âge est évalué jour par jour (CSG-02).
//! * Un dossier soumis (`a_valider`) ne se modifie plus : il faut le **renvoyer** avec un motif.

use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::dossier_stage::{
    calculer_exigences, controler_horaires, etat, soumission_possible, valider_horaires,
    ContexteControle, FaitsExigences, Horaires, HorairesErreur, Niveau, Plage, StatutExigence,
};
use domain_eleve::stage_reglementaire::{controler_reglementaire, exigences_reglementaires};
use domain_eleve::StageErreur;
use ent_auth::Action;
use ent_types::stages::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt};
use crate::stage_repo::{ecriture, refus_stage};
use crate::stages_reglementaire::{
    exigences_derogees, lire_reglement, relever_faits, DossierReglementaire,
};
use crate::stages_st1::{evenement, fin, introuvable, personne_de, tenant};

type R<T> = Result<T, EntDbError>;

const EV_CREE: &str = "stages.stage_cree";
const EV_MODIFIE: &str = "stages.stage_modifie";
const EV_HORAIRES: &str = "stages.horaires_modifies";
const EV_ACTIVITES: &str = "stages.activites_modifiees";
const EV_TRANSITION: &str = "stages.stage_transition";

const MAX_ACTIVITES: usize = 50;

fn refus_horaires(_: HorairesErreur) -> EntDbError {
    refus_stage(StageErreur::HorairesInvalides)
}

fn plages_domaine(v: &[PlageStageDto]) -> Vec<Plage> {
    v.iter()
        .map(|p| Plage {
            debut: p.debut_min,
            fin: p.fin_min,
        })
        .collect()
}

fn plages_dto(v: &[Plage]) -> Vec<PlageStageDto> {
    v.iter()
        .map(|p| PlageStageDto {
            debut_min: p.debut,
            fin_min: p.fin,
        })
        .collect()
}

fn niveau_code(n: Niveau) -> &'static str {
    match n {
        Niveau::Bloquant => "bloquant",
        Niveau::Alerte => "alerte",
    }
}

struct Ligne {
    eleve_id: Uuid,
    eleve_nom: String,
    eleve_prenom: String,
    classe: Option<String>,
    naissance: Option<NaiveDate>,
    dispositif_code: String,
    observation_seule: bool,
    periode_id: Option<Uuid>,
    periode_libelle: Option<String>,
    periode_etat: Option<String>,
    periode_bornes: Option<(NaiveDate, NaiveDate)>,
    entreprise_id: Option<Uuid>,
    organisme: Option<String>,
    organisme_etat: Option<String>,
    site_id: Option<Uuid>,
    tuteur_contact_id: Option<Uuid>,
    signataire_contact_id: Option<Uuid>,
    referent_personne_id: Option<Uuid>,
    du: Option<NaiveDate>,
    au: Option<NaiveDate>,
    etat: String,
    travaux_reglementes: bool,
    suivi_mode: Option<String>,
    version: i32,
}

#[derive(sqlx::FromRow)]
struct Brute {
    eleve_id: Uuid,
    eleve_nom: String,
    eleve_prenom: String,
    classe: Option<String>,
    naissance: Option<NaiveDate>,
    dispositif_code: String,
    observation_seule: bool,
    periode_id: Option<Uuid>,
    periode_libelle: Option<String>,
    periode_etat: Option<String>,
    periode_du: Option<NaiveDate>,
    periode_au: Option<NaiveDate>,
    entreprise_id: Option<Uuid>,
    organisme: Option<String>,
    organisme_etat: Option<String>,
    site_id: Option<Uuid>,
    tuteur_contact_id: Option<Uuid>,
    signataire_contact_id: Option<Uuid>,
    referent_personne_id: Option<Uuid>,
    du: Option<NaiveDate>,
    au: Option<NaiveDate>,
    etat: String,
    travaux_reglementes: bool,
    suivi_mode: Option<String>,
    version: i32,
}

async fn lire_ligne(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> R<Option<Ligne>> {
    let r: Option<Brute> = sqlx::query_as(
        "SELECT s.eleve_id, e.nom AS eleve_nom, e.prenom AS eleve_prenom, e.classe,
                e.date_naissance AS naissance, s.dispositif_code, d.observation_seule,
                s.periode_id, p.libelle AS periode_libelle, p.etat AS periode_etat,
                p.du AS periode_du, p.au AS periode_au,
                s.entreprise_id, o.raison_sociale AS organisme, o.etat AS organisme_etat,
                s.site_id, s.tuteur_contact_id, s.signataire_contact_id, s.referent_personne_id,
                s.du, s.au, s.etat, s.travaux_reglementes, s.suivi_mode, s.version
           FROM ent_stage s
           JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id
           JOIN ref_stage_dispositif d ON d.code = s.dispositif_code
           LEFT JOIN ent_stage_periode p ON p.etablissement_id = s.etablissement_id AND p.id = s.periode_id
           LEFT JOIN ent_entreprise o ON o.etablissement_id = s.etablissement_id AND o.id = s.entreprise_id
          WHERE s.etablissement_id = $1 AND s.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(ecriture)?;
    Ok(r.map(|b| Ligne {
        eleve_id: b.eleve_id,
        eleve_nom: b.eleve_nom,
        eleve_prenom: b.eleve_prenom,
        classe: b.classe,
        naissance: b.naissance,
        dispositif_code: b.dispositif_code,
        observation_seule: b.observation_seule,
        periode_id: b.periode_id,
        periode_libelle: b.periode_libelle,
        periode_etat: b.periode_etat,
        periode_bornes: b.periode_du.zip(b.periode_au),
        entreprise_id: b.entreprise_id,
        organisme: b.organisme,
        organisme_etat: b.organisme_etat,
        site_id: b.site_id,
        tuteur_contact_id: b.tuteur_contact_id,
        signataire_contact_id: b.signataire_contact_id,
        referent_personne_id: b.referent_personne_id,
        du: b.du,
        au: b.au,
        etat: b.etat,
        travaux_reglementes: b.travaux_reglementes,
        suivi_mode: b.suivi_mode,
        version: b.version,
    }))
}

pub(crate) async fn lire_horaires(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> R<Horaires> {
    let types: Vec<(i16, i16, i16)> = sqlx::query_as(
        "SELECT jour_semaine, debut_min, fin_min FROM ent_stage_horaire_type
          WHERE etablissement_id = $1 AND stage_id = $2 ORDER BY jour_semaine, debut_min",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(ecriture)?;
    let mut h = Horaires::default();
    for (j, d, f) in types {
        h.semaine_type[(j as usize).clamp(1, 7) - 1].push(Plage {
            debut: d as u16,
            fin: f as u16,
        });
    }
    let exc: Vec<(NaiveDate, Option<i16>, Option<i16>)> = sqlx::query_as(
        "SELECT jour, debut_min, fin_min FROM ent_stage_horaire_exception
          WHERE etablissement_id = $1 AND stage_id = $2 ORDER BY jour, ordre, debut_min",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(ecriture)?;
    for (jour, d, f) in exc {
        match h.exceptions.iter_mut().find(|(j, _)| *j == jour) {
            Some((_, v)) => {
                if let (Some(d), Some(f)) = (d, f) {
                    v.push(Plage {
                        debut: d as u16,
                        fin: f as u16,
                    });
                }
            }
            None => {
                let v = match (d, f) {
                    (Some(d), Some(f)) => vec![Plage {
                        debut: d as u16,
                        fin: f as u16,
                    }],
                    _ => vec![],
                };
                h.exceptions.push((jour, v));
            }
        }
    }
    Ok(h)
}

fn horaires_dto(h: &Horaires) -> HorairesStageDto {
    HorairesStageDto {
        semaine_type: h
            .semaine_type
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.is_empty())
            .map(|(i, p)| JourTypeDto {
                jour_semaine: i as u8 + 1,
                plages: plages_dto(p),
            })
            .collect(),
        exceptions: h
            .exceptions
            .iter()
            .map(|(j, p)| ExceptionHoraireDto {
                jour: *j,
                plages: plages_dto(p),
            })
            .collect(),
    }
}

/// Le dossier complet, exigences et contrôles recalculés.
pub(crate) async fn charger(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> R<StageDto> {
    let l = lire_ligne(&mut *conn, etab, id)
        .await?
        .ok_or_else(introuvable)?;
    let h = lire_horaires(&mut *conn, etab, id).await?;
    let activites: Vec<(String,)> = sqlx::query_as(
        "SELECT libelle FROM ent_stage_activite WHERE etablissement_id = $1 AND stage_id = $2 ORDER BY ordre",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(ecriture)?;
    let journal: Vec<(
        DateTime<Utc>,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
    )> = sqlx::query_as(
        "SELECT a, type, etat_avant, etat_apres, motif_texte FROM ent_stage_fait
          WHERE etablissement_id = $1 AND stage_id = $2 ORDER BY a, id",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(ecriture)?;
    let assurance: Option<(bool,)> = sqlx::query_as(
        "SELECT assureur_nom IS NOT NULL AND assurance_contrat IS NOT NULL
           FROM ent_stage_parametre WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(ecriture)?;
    let tuteur: Option<(bool,)> = match l.tuteur_contact_id {
        Some(t) => sqlx::query_as(
            "SELECT email IS NOT NULL OR telephone IS NOT NULL FROM ent_entreprise_contact
              WHERE etablissement_id = $1 AND id = $2 AND actif",
        )
        .bind(etab)
        .bind(t)
        .fetch_optional(&mut *conn)
        .await
        .map_err(ecriture)?,
        None => None,
    };

    let reglement = lire_reglement(&mut *conn, etab, id).await?;
    let mut controles: Vec<ControleStageDto> = Vec::new();
    let mut exig_reglement = Vec::new();
    let mut horaires_bloquants = false;
    if let (Some(du), Some(au)) = (l.du, l.au) {
        let naissance = l
            .naissance
            .unwrap_or_else(|| du - chrono::Duration::days(14 * 365 + 4));
        let ctx = ContexteControle {
            naissance,
            du,
            au,
            observation_seule: l.observation_seule,
            periode: l.periode_bornes,
            nuit_autorisee: reglement.nuit_autorisee_le.is_some(),
            derogation_semaine_min: u16::try_from(reglement.derogation_duree_minutes).unwrap_or(0),
        };
        let de_horaires = controler_horaires(&h, &ctx);
        horaires_bloquants = de_horaires.iter().any(|c| c.niveau == Niveau::Bloquant);
        let faits = relever_faits(
            &mut *conn,
            etab,
            &DossierReglementaire {
                stage_id: id,
                eleve_id: l.eleve_id,
                entreprise_id: l.entreprise_id,
                referent_personne_id: l.referent_personne_id,
                naissance,
                du,
                au,
                observation_seule: l.observation_seule,
                travaux_reglementes: l.travaux_reglementes,
            },
            &h,
            &reglement,
        )
        .await?;
        let reglementaires = controler_reglementaire(&faits);
        exig_reglement = exigences_reglementaires(&faits, &reglementaires);
        controles = de_horaires
            .into_iter()
            .chain(reglementaires)
            .map(|c| ControleStageDto {
                code: c.code.to_string(),
                niveau: niveau_code(c.niveau).to_string(),
                premier_jour: c.premier_jour,
                nb_jours: c.nb_jours,
            })
            .collect();
        if l.naissance.is_none() {
            controles.push(ControleStageDto {
                code: "naissance_inconnue".into(),
                niveau: "alerte".into(),
                premier_jour: None,
                nb_jours: 0,
            });
        }
    }
    // Réglage « stage chez un proche » : un tuteur ou un signataire qui est aussi responsable de l'élève.
    let jour = crate::documents_signature_repo::jour_etab(&mut *conn, etab).await?;
    let responsables: Vec<Uuid> = crate::documents_natures::titulaires_destinataires(
        &mut *conn,
        etab,
        l.eleve_id,
        jour,
        crate::documents_natures::vue_titulaires(crate::documents::CONVENTION_STAGE.code, None),
    )
    .await?
    .iter()
    .filter_map(|t| t.personne_id)
    .collect();
    let (proche, interdit): (bool, bool) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_entreprise_contact c
                  JOIN ent_personne p ON p.etablissement_id = c.etablissement_id AND p.id = ANY($3)
                  LEFT JOIN ent_user u ON u.id = p.user_id
                 WHERE c.etablissement_id = $1 AND c.id = ANY($2)
                   AND ((lower(c.nom) = lower(p.nom) AND lower(c.prenom) = lower(p.prenom))
                        OR lower(c.email) IN (lower(p.email), lower(u.email)))),
                COALESCE((SELECT stage_famille = 'interdit' FROM ent_stage_parametre WHERE etablissement_id = $1), false)",
    )
    .bind(etab)
    .bind([l.tuteur_contact_id, l.signataire_contact_id].into_iter().flatten().collect::<Vec<Uuid>>())
    .bind(&responsables)
    .fetch_one(&mut *conn)
    .await
    .map_err(ecriture)?;
    if proche {
        controles.push(ControleStageDto {
            code: "stage_proche".into(),
            niveau: if interdit { "bloquant" } else { "alerte" }.into(),
            premier_jour: None,
            nb_jours: 0,
        });
    }
    let derogees = exigences_derogees(&mut *conn, etab, id).await?;
    let faits = FaitsExigences {
        organisme: l.entreprise_id.is_some(),
        organisme_interdit: l.organisme_etat.as_deref() == Some("interdit"),
        site: l.site_id.is_some(),
        tuteur_designe: l.tuteur_contact_id.is_some(),
        tuteur_avec_canal: tuteur.is_some_and(|(c,)| c),
        referent: l.referent_personne_id.is_some(),
        dates: l.du.is_some(),
        periode_publiee_ou_absente: l.periode_id.is_none()
            || l.periode_etat.as_deref() == Some("publiee"),
        horaires_saisis: !h.est_vide(),
        horaires_bloquants,
        assurance_renseignee: assurance.is_some_and(|(a,)| a),
        activites: !activites.is_empty(),
        observation_seule: l.observation_seule,
    };
    let mut exig = calculer_exigences(&faits);
    exig.extend(exig_reglement);
    let possible = soumission_possible(&exig) && controles.iter().all(|c| c.niveau != "bloquant");
    Ok(StageDto {
        id,
        eleve_id: l.eleve_id,
        eleve_nom: l.eleve_nom,
        eleve_prenom: l.eleve_prenom,
        classe: l.classe,
        dispositif_code: l.dispositif_code,
        periode_id: l.periode_id,
        periode_libelle: l.periode_libelle,
        entreprise_id: l.entreprise_id,
        organisme: l.organisme,
        site_id: l.site_id,
        tuteur_contact_id: l.tuteur_contact_id,
        signataire_contact_id: l.signataire_contact_id,
        referent_personne_id: l.referent_personne_id,
        du: l.du,
        au: l.au,
        etat: l.etat,
        travaux_reglementes: l.travaux_reglementes,
        suivi_mode: l.suivi_mode,
        horaires: horaires_dto(&h),
        activites: activites.into_iter().map(|(a,)| a).collect(),
        exigences: exig
            .into_iter()
            .map(|e| ExigenceStageDto {
                statut: if !e.legale
                    && e.statut == StatutExigence::Attendue
                    && derogees.iter().any(|d| d.as_str() == e.code)
                {
                    "derogee".to_string()
                } else {
                    e.statut.code().to_string()
                },
                code: e.code.to_string(),
                legale: e.legale,
            })
            .collect(),
        controles,
        soumission_possible: possible,
        journal: journal
            .into_iter()
            .map(|(a, t, av, ap, m)| FaitStageDto {
                a,
                type_fait: t,
                etat_avant: av,
                etat_apres: ap,
                motif: m,
            })
            .collect(),
        version: l.version,
    })
}

pub(crate) async fn journaliser(
    conn: &mut PgConnection,
    etab: Uuid,
    stage: Uuid,
    type_fait: &str,
    avant: Option<&str>,
    apres: Option<&str>,
    motif: Option<&str>,
    personne: Option<Uuid>,
) -> R<()> {
    sqlx::query(
        "INSERT INTO ent_stage_fait (id, etablissement_id, stage_id, type, etat_avant, etat_apres, motif_texte,
                                     acteur_type, acteur_ref)
         VALUES ($1,$2,$3,$4,$5,$6,$7,'personne',$8)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(stage)
    .bind(type_fait)
    .bind(avant)
    .bind(apres)
    .bind(motif)
    .bind(personne)
    .execute(conn)
    .await
    .map_err(ecriture)?;
    Ok(())
}

/// Verrouille le dossier, contrôle la version et renvoie son état.
pub(crate) async fn verrouiller(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    version: i32,
) -> R<String> {
    let r: Option<(String, i32)> = sqlx::query_as(
        "SELECT etat, version FROM ent_stage WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(ecriture)?;
    let (e, v) = r.ok_or_else(introuvable)?;
    if v != version {
        return Err(refus_stage(StageErreur::ConflitDeVersion));
    }
    Ok(e)
}

pub(crate) async fn incrementer(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> R<()> {
    sqlx::query("UPDATE ent_stage SET version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .execute(conn)
        .await
        .map_err(ecriture)?;
    Ok(())
}

/// Références de la fiche : même établissement (RLS), organisme non interdit, site et contacts de cet
/// organisme et actifs, période publiée du même dispositif, référent connu.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn verifier_references(
    conn: &mut PgConnection,
    etab: Uuid,
    dispositif: &str,
    periode_id: Option<Uuid>,
    entreprise_id: Option<Uuid>,
    site_id: Option<Uuid>,
    contacts: [Option<Uuid>; 2],
    referent: Option<Uuid>,
    du: Option<NaiveDate>,
    au: Option<NaiveDate>,
    suivi_mode: Option<&str>,
) -> R<()> {
    let incoherent = || refus_stage(StageErreur::StageIncoherent);
    if du.is_some() != au.is_some() || du.zip(au).is_some_and(|(d, a)| a < d) {
        return Err(refus_stage(StageErreur::DatesInvalides));
    }
    if let Some((d, a)) = du.zip(au) {
        if (a - d).num_days() > 366 {
            return Err(refus_stage(StageErreur::DatesInvalides));
        }
    }
    if suivi_mode.is_some_and(|m| !MODES_SUIVI.iter().any(|(c, _)| *c == m)) {
        return Err(incoherent());
    }
    if let Some(p) = periode_id {
        let r: Option<(String, String)> = sqlx::query_as(
            "SELECT dispositif_code, etat FROM ent_stage_periode WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(p)
        .fetch_optional(&mut *conn)
        .await
        .map_err(ecriture)?;
        match r {
            Some((d, e)) if d == dispositif && e == "publiee" => {}
            _ => return Err(incoherent()),
        }
    }
    if entreprise_id.is_none() && (site_id.is_some() || contacts.iter().any(Option::is_some)) {
        return Err(incoherent());
    }
    if let Some(o) = entreprise_id {
        let r: Option<(String,)> = sqlx::query_as(
            "SELECT etat FROM ent_entreprise WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(o)
        .fetch_optional(&mut *conn)
        .await
        .map_err(ecriture)?;
        match r {
            None => return Err(incoherent()),
            Some((e,)) if e == "interdit" => {
                return Err(refus_stage(StageErreur::OrganismeInterdit))
            }
            Some(_) => {}
        }
        if let Some(s) = site_id {
            let ok: Option<(bool,)> = sqlx::query_as(
                "SELECT actif FROM ent_entreprise_site WHERE etablissement_id = $1 AND id = $2 AND entreprise_id = $3",
            )
            .bind(etab)
            .bind(s)
            .bind(o)
            .fetch_optional(&mut *conn)
            .await
            .map_err(ecriture)?;
            if !ok.is_some_and(|(a,)| a) {
                return Err(incoherent());
            }
        }
        for c in contacts.into_iter().flatten() {
            let ok: Option<(bool,)> = sqlx::query_as(
                "SELECT actif FROM ent_entreprise_contact WHERE etablissement_id = $1 AND id = $2 AND entreprise_id = $3",
            )
            .bind(etab)
            .bind(c)
            .bind(o)
            .fetch_optional(&mut *conn)
            .await
            .map_err(ecriture)?;
            if !ok.is_some_and(|(a,)| a) {
                return Err(incoherent());
            }
        }
    }
    if let Some(r) = referent {
        let ok: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM ent_personne WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(r)
                .fetch_optional(&mut *conn)
                .await
                .map_err(ecriture)?;
        if ok.is_none() {
            return Err(incoherent());
        }
    }
    Ok(())
}

/// `recherche` tant qu'il manque l'organisme ou les dates, `trouve` dès qu'ils sont connus.
fn etat_derive(courant: &str, entreprise: bool, dates: bool) -> String {
    if matches!(courant, etat::RECHERCHE | etat::TROUVE) {
        if entreprise && dates {
            etat::TROUVE
        } else {
            etat::RECHERCHE
        }
        .to_string()
    } else {
        courant.to_string()
    }
}

fn motif_valide(m: Option<&str>) -> R<Option<String>> {
    match m.map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) if t.chars().count() <= 500 => Ok(Some(t.to_string())),
        Some(_) => Err(refus_stage(StageErreur::MotifStageRequis)),
        None => Ok(None),
    }
}

impl PgEnt {
    pub(crate) async fn peut_lire_dossiers(&self, etab: Uuid, acteur: Uuid, role: &str) -> R<bool> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::StagesPreparer)
            .await?
        {
            return Ok(true);
        }
        self.peut_lire_stages_etablissement(etab, acteur, role)
            .await
    }

    /// STG-161 : liste des dossiers (filtrables). `stages.lire` ou `stages.preparer`.
    pub async fn dossiers_stage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        filtre: &FiltreStagesDossiers,
    ) -> R<Vec<StageListeDto>> {
        if !self.peut_lire_dossiers(etab, acteur, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = tenant(self.pool(), etab).await?;
        #[allow(clippy::type_complexity)]
        let lignes: Vec<(
            Uuid, Uuid, String, String, Option<String>, String, Option<Uuid>, Option<String>, Option<NaiveDate>,
            Option<NaiveDate>, String, i32,
        )> = sqlx::query_as(
            "SELECT s.id, s.eleve_id, e.nom, e.prenom, e.classe, s.dispositif_code, s.periode_id, o.raison_sociale,
                    s.du, s.au, s.etat, s.version
               FROM ent_stage s
               JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id
               LEFT JOIN ent_entreprise o ON o.etablissement_id = s.etablissement_id AND o.id = s.entreprise_id
              WHERE s.etablissement_id = $1
                AND ($2::uuid IS NULL OR s.periode_id = $2)
                AND ($3::uuid IS NULL OR s.eleve_id = $3)
                AND ($4::text IS NULL OR s.etat = $4)
              ORDER BY e.nom, e.prenom, s.du NULLS LAST, s.id
              LIMIT 1000",
        )
        .bind(etab)
        .bind(filtre.periode_id)
        .bind(filtre.eleve_id)
        .bind(filtre.etat.as_deref())
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        let mut dossiers: Vec<StageListeDto> = lignes
            .into_iter()
            .map(
                |(
                    id,
                    eleve_id,
                    eleve_nom,
                    eleve_prenom,
                    classe,
                    dispositif_code,
                    periode_id,
                    organisme,
                    du,
                    au,
                    etat,
                    version,
                )| {
                    StageListeDto {
                        id,
                        eleve_id,
                        eleve_nom,
                        eleve_prenom,
                        classe,
                        dispositif_code,
                        periode_id,
                        organisme,
                        du,
                        au,
                        etat,
                        version,
                    }
                },
            )
            .collect();
        // Un élève protégé n'apparaît pas aux tiers, même au personnel des stages.
        self.retirer_eleves_caches(etab, acteur, role, &mut dossiers, |d| d.eleve_id)
            .await?;
        Ok(dossiers)
    }

    /// STG-130 (aide au choix) : le personnel qu'on peut désigner référent d'un stage (comptes d'enseignants,
    /// CPE, direction et secrétariat de l'établissement). Pas d'adresse ni de téléphone.
    pub async fn referents_stage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> R<Vec<ReferentStageDto>> {
        if !self.peut_lire_dossiers(etab, acteur, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let l: Vec<(Uuid, String, Option<String>, String)> = sqlx::query_as(
            "SELECT DISTINCT p.id, p.nom, p.prenom, m.role
               FROM ent_personne p
               JOIN ent_membership m ON m.user_id = p.user_id AND m.etablissement_id = p.etablissement_id
              WHERE p.etablissement_id = $1 AND p.fusionnee_dans IS NULL
                AND m.role IN ('prof', 'cpe', 'direction', 'administratif')
              ORDER BY p.nom, p.prenom, p.id
              LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        Ok(l.into_iter()
            .map(|(id, nom, prenom, role)| ReferentStageDto {
                id,
                nom,
                prenom,
                role,
            })
            .collect())
    }

    /// STG-179 : le dossier avec ses exigences et ses contrôles.
    pub async fn dossier_stage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> R<StageDto> {
        if !self.peut_lire_dossiers(etab, acteur, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let dossier = charger(&mut tx, etab, id).await?;
        // Vaut aussi pour la convention et son PDF, qui passent par cette lecture.
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, dossier.eleve_id)
            .await?;
        Ok(dossier)
    }

    /// STG-162, STG-178 : crée le dossier (`recherche`, ou `trouve` si l'organisme et les dates sont connus).
    pub async fn creer_dossier_stage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        b: CreerStageBody,
    ) -> R<StageDto> {
        self.exiger_stage(etab, acteur, role, Action::StagesPreparer)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        // Dispositif : celui de la période, sinon celui qui est demandé ; toujours activé dans l'établissement.
        let dispositif = match (b.periode_id, b.dispositif_code.as_deref()) {
            (Some(p), demande) => {
                let r: Option<(String,)> = sqlx::query_as(
                    "SELECT dispositif_code FROM ent_stage_periode WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(p)
                .fetch_optional(&mut *tx)
                .await
                .map_err(ecriture)?;
                let (d,) = r.ok_or_else(|| refus_stage(StageErreur::StageIncoherent))?;
                if demande.is_some_and(|x| x != d) {
                    return Err(refus_stage(StageErreur::StageIncoherent));
                }
                d
            }
            (None, Some(d)) => d.to_string(),
            (None, None) => return Err(refus_stage(StageErreur::DispositifInconnu)),
        };
        let actif: Option<(bool,)> = sqlx::query_as(
            "SELECT COALESCE((SELECT actif FROM ent_stage_dispositif_etab
                               WHERE etablissement_id = $1 AND dispositif_code = r.code), false)
               FROM ref_stage_dispositif r WHERE r.code = $2",
        )
        .bind(etab)
        .bind(&dispositif)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        match actif {
            None => return Err(refus_stage(StageErreur::DispositifInconnu)),
            Some((false,)) => return Err(refus_stage(StageErreur::DispositifInactif)),
            Some((true,)) => {}
        }
        let eleve: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(b.eleve_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(ecriture)?;
        if eleve.is_none() {
            return Err(introuvable());
        }
        verifier_references(
            &mut tx,
            etab,
            &dispositif,
            b.periode_id,
            b.entreprise_id,
            b.site_id,
            [b.tuteur_contact_id, b.signataire_contact_id],
            b.referent_personne_id,
            b.du,
            b.au,
            b.suivi_mode.as_deref(),
        )
        .await?;
        let personne = personne_de(&mut tx, etab, acteur).await?;
        let id = Uuid::new_v4();
        let etat0 = etat_derive(etat::RECHERCHE, b.entreprise_id.is_some(), b.du.is_some());
        sqlx::query(
            "INSERT INTO ent_stage
                (id, etablissement_id, eleve_id, periode_id, dispositif_code, entreprise_id, site_id,
                 tuteur_contact_id, signataire_contact_id, referent_personne_id, du, au, etat,
                 travaux_reglementes, suivi_mode, cree_par_personne_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16)",
        )
        .bind(id)
        .bind(etab)
        .bind(b.eleve_id)
        .bind(b.periode_id)
        .bind(&dispositif)
        .bind(b.entreprise_id)
        .bind(b.site_id)
        .bind(b.tuteur_contact_id)
        .bind(b.signataire_contact_id)
        .bind(b.referent_personne_id)
        .bind(b.du)
        .bind(b.au)
        .bind(&etat0)
        .bind(b.travaux_reglementes)
        .bind(b.suivi_mode.as_deref())
        .bind(personne)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        journaliser(
            &mut tx,
            etab,
            id,
            "cree",
            None,
            Some(&etat0),
            None,
            personne,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            EV_CREE,
            id,
            acteur,
            json!({ "stage_id": id, "eleve_id": b.eleve_id, "dispositif": dispositif, "etat": etat0 }),
        )
        .await?;
        let dto = charger(&mut tx, etab, id).await?;
        fin(tx).await?;
        Ok(dto)
    }

    /// STG-163, STG-167, STG-175, STG-178 : remplace la fiche (organisme, site, tuteur, signataire, référent,
    /// dates, suivi). Refusée hors des états modifiables.
    pub async fn modifier_dossier_stage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        b: ModifierStageBody,
    ) -> R<StageDto> {
        self.exiger_stage(etab, acteur, role, Action::StagesPreparer)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let courant = verrouiller(&mut tx, etab, id, b.version).await?;
        if !etat::modifiable(&courant) {
            return Err(refus_stage(StageErreur::StageNonModifiable));
        }
        let (dispositif,): (String,) = sqlx::query_as(
            "SELECT dispositif_code FROM ent_stage WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        verifier_references(
            &mut tx,
            etab,
            &dispositif,
            b.periode_id,
            b.entreprise_id,
            b.site_id,
            [b.tuteur_contact_id, b.signataire_contact_id],
            b.referent_personne_id,
            b.du,
            b.au,
            b.suivi_mode.as_deref(),
        )
        .await?;
        let nouvel = etat_derive(&courant, b.entreprise_id.is_some(), b.du.is_some());
        let personne = personne_de(&mut tx, etab, acteur).await?;
        // Des exceptions hors des nouvelles dates n'ont plus de sens : elles sont retirées avec le journal.
        if let (Some(du), Some(au)) = (b.du, b.au) {
            sqlx::query(
                "DELETE FROM ent_stage_horaire_exception
                  WHERE etablissement_id = $1 AND stage_id = $2 AND (jour < $3 OR jour > $4)",
            )
            .bind(etab)
            .bind(id)
            .bind(du)
            .bind(au)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        } else {
            sqlx::query("DELETE FROM ent_stage_horaire_exception WHERE etablissement_id = $1 AND stage_id = $2")
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(ecriture)?;
        }
        sqlx::query(
            "UPDATE ent_stage SET periode_id = $3, entreprise_id = $4, site_id = $5, tuteur_contact_id = $6,
                    signataire_contact_id = $7, referent_personne_id = $8, du = $9, au = $10, etat = $11,
                    travaux_reglementes = $12, suivi_mode = $13
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(b.periode_id)
        .bind(b.entreprise_id)
        .bind(b.site_id)
        .bind(b.tuteur_contact_id)
        .bind(b.signataire_contact_id)
        .bind(b.referent_personne_id)
        .bind(b.du)
        .bind(b.au)
        .bind(&nouvel)
        .bind(b.travaux_reglementes)
        .bind(b.suivi_mode.as_deref())
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        incrementer(&mut tx, etab, id).await?;
        journaliser(
            &mut tx,
            etab,
            id,
            "modifie",
            Some(&courant),
            Some(&nouvel),
            None,
            personne,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            EV_MODIFIE,
            id,
            acteur,
            json!({
                "stage_id": id,
                "etat": nouvel,
                "du": b.du.map(|d| d.to_string()),
                "au": b.au.map(|d| d.to_string()),
            }),
        )
        .await?;
        let dto = charger(&mut tx, etab, id).await?;
        fin(tx).await?;
        Ok(dto)
    }

    /// STG-180, STG-181 : remplace la semaine type et les exceptions. Les dates du stage doivent exister.
    pub async fn definir_horaires_stage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        b: DefinirHorairesBody,
    ) -> R<StageDto> {
        self.exiger_stage(etab, acteur, role, Action::StagesPreparer)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let courant = verrouiller(&mut tx, etab, id, b.version).await?;
        if !etat::modifiable(&courant) {
            return Err(refus_stage(StageErreur::StageNonModifiable));
        }
        let dates: (Option<NaiveDate>, Option<NaiveDate>) =
            sqlx::query_as("SELECT du, au FROM ent_stage WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(ecriture)?;
        let (Some(du), Some(au)) = dates else {
            return Err(refus_stage(StageErreur::StageSansDates));
        };
        let h = valider_horaires(
            b.semaine_type
                .iter()
                .map(|j| (j.jour_semaine, plages_domaine(&j.plages)))
                .collect(),
            b.exceptions
                .iter()
                .map(|e| (e.jour, plages_domaine(&e.plages)))
                .collect(),
            du,
            au,
        )
        .map_err(refus_horaires)?;
        sqlx::query(
            "DELETE FROM ent_stage_horaire_type WHERE etablissement_id = $1 AND stage_id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        sqlx::query(
            "DELETE FROM ent_stage_horaire_exception WHERE etablissement_id = $1 AND stage_id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        for (i, plages) in h.semaine_type.iter().enumerate() {
            for (ordre, p) in plages.iter().enumerate() {
                sqlx::query(
                    "INSERT INTO ent_stage_horaire_type (id, etablissement_id, stage_id, jour_semaine, debut_min, fin_min, ordre)
                     VALUES ($1,$2,$3,$4,$5,$6,$7)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(i as i16 + 1)
                .bind(p.debut as i16)
                .bind(p.fin as i16)
                .bind(ordre as i16)
                .execute(&mut *tx)
                .await
                .map_err(ecriture)?;
            }
        }
        for (jour, plages) in &h.exceptions {
            if plages.is_empty() {
                sqlx::query(
                    "INSERT INTO ent_stage_horaire_exception (id, etablissement_id, stage_id, jour, ordre)
                     VALUES ($1,$2,$3,$4,0)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(jour)
                .execute(&mut *tx)
                .await
                .map_err(ecriture)?;
            }
            for (ordre, p) in plages.iter().enumerate() {
                sqlx::query(
                    "INSERT INTO ent_stage_horaire_exception (id, etablissement_id, stage_id, jour, debut_min, fin_min, ordre)
                     VALUES ($1,$2,$3,$4,$5,$6,$7)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(jour)
                .bind(p.debut as i16)
                .bind(p.fin as i16)
                .bind(ordre as i16)
                .execute(&mut *tx)
                .await
                .map_err(ecriture)?;
            }
        }
        incrementer(&mut tx, etab, id).await?;
        let personne = personne_de(&mut tx, etab, acteur).await?;
        journaliser(
            &mut tx,
            etab,
            id,
            "horaires",
            Some(&courant),
            Some(&courant),
            None,
            personne,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            EV_HORAIRES,
            id,
            acteur,
            json!({ "stage_id": id }),
        )
        .await?;
        let dto = charger(&mut tx, etab, id).await?;
        fin(tx).await?;
        Ok(dto)
    }

    /// STG-168 (version simple) : remplace les activités confiées.
    pub async fn definir_activites_stage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        b: DefinirActivitesBody,
    ) -> R<StageDto> {
        self.exiger_stage(etab, acteur, role, Action::StagesPreparer)
            .await?;
        let libelles: Vec<String> = b.activites.iter().map(|a| a.trim().to_string()).collect();
        if libelles.len() > MAX_ACTIVITES
            || libelles
                .iter()
                .any(|a| a.is_empty() || a.chars().count() > 300)
        {
            return Err(refus_stage(StageErreur::ActivitesInvalides));
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let courant = verrouiller(&mut tx, etab, id, b.version).await?;
        if !etat::modifiable(&courant) {
            return Err(refus_stage(StageErreur::StageNonModifiable));
        }
        sqlx::query("DELETE FROM ent_stage_activite WHERE etablissement_id = $1 AND stage_id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        for (i, l) in libelles.iter().enumerate() {
            sqlx::query(
                "INSERT INTO ent_stage_activite (id, etablissement_id, stage_id, ordre, libelle) VALUES ($1,$2,$3,$4,$5)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(i as i16)
            .bind(l)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        }
        incrementer(&mut tx, etab, id).await?;
        evenement(
            &mut tx,
            etab,
            EV_ACTIVITES,
            id,
            acteur,
            json!({ "stage_id": id, "nombre": libelles.len() }),
        )
        .await?;
        let dto = charger(&mut tx, etab, id).await?;
        fin(tx).await?;
        Ok(dto)
    }

    /// STG-163, STG-164 : `en_preparation`, `a_valider` (exigences et contrôles vérifiés par le serveur),
    /// `a_corriger` (motif obligatoire), `annule` (motif obligatoire).
    /// STG-227 : un stage annulé par erreur se rétablit, par la direction, dans les sept jours. Il reprend son état d'avant ;
    /// une convention annulée ne revient pas : le dossier repart alors de la préparation.
    pub async fn stages_retablir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        version: i32,
    ) -> R<StageDto> {
        self.exiger_stage(etab, acteur, role, Action::StagesPreparer)
            .await?;
        if role != "direction" {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let courant = verrouiller(&mut tx, etab, id, version).await?;
        let annulation: Option<Option<String>> = sqlx::query_scalar(
            "SELECT etat_avant FROM ent_stage_fait WHERE etablissement_id = $1 AND stage_id = $2 AND etat_apres = $3
                AND a > now() - interval '7 days' ORDER BY a DESC LIMIT 1",
        )
        .bind(etab)
        .bind(id)
        .bind(etat::ANNULE)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (true, Some(avant)) = (courant == etat::ANNULE, annulation) else {
            return Err(refus_stage(StageErreur::EtatStageInvalide));
        };
        let vers = match avant.as_deref() {
            Some(
                a @ (etat::RECHERCHE | etat::TROUVE | etat::EN_PREPARATION | etat::A_CORRIGER),
            ) => a.to_string(),
            _ => etat::EN_PREPARATION.to_string(),
        };
        sqlx::query("UPDATE ent_stage SET etat = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&vers)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        incrementer(&mut tx, etab, id).await?;
        let personne = personne_de(&mut tx, etab, acteur).await?;
        journaliser(
            &mut tx,
            etab,
            id,
            "retablissement",
            Some(&courant),
            Some(&vers),
            None,
            personne,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            EV_TRANSITION,
            id,
            acteur,
            json!({ "stage_id": id, "de": courant, "vers": vers }),
        )
        .await?;
        let dto = charger(&mut tx, etab, id).await?;
        fin(tx).await?;
        Ok(dto)
    }

    pub async fn transition_stage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        b: TransitionStageBody,
    ) -> R<StageDto> {
        self.exiger_stage(etab, acteur, role, Action::StagesPreparer)
            .await?;
        if !TRANSITIONS_STAGE.iter().any(|(c, _)| *c == b.vers) {
            return Err(refus_stage(StageErreur::EtatStageInvalide));
        }
        let motif = motif_valide(b.motif.as_deref())?;
        if matches!(b.vers.as_str(), etat::A_CORRIGER | etat::ANNULE) && motif.is_none() {
            return Err(refus_stage(StageErreur::MotifStageRequis));
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let courant = verrouiller(&mut tx, etab, id, b.version).await?;
        if !etat::transition_permise(&courant, &b.vers) {
            return Err(refus_stage(StageErreur::EtatStageInvalide));
        }
        if b.vers == etat::A_VALIDER {
            let d = charger(&mut tx, etab, id).await?;
            if !d.soumission_possible {
                return Err(refus_stage(StageErreur::SoumissionImpossible));
            }
            // STG-295 : le compteur de gratification est signalé au moment où le dossier s'engage.
            if d.controles.iter().any(|c| c.code == "gratification_seuil") {
                evenement(
                    &mut tx,
                    etab,
                    "stages.gratification_seuil",
                    id,
                    acteur,
                    json!({ "stage_id": id }),
                )
                .await?;
            }
        }
        sqlx::query("UPDATE ent_stage SET etat = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&b.vers)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        incrementer(&mut tx, etab, id).await?;
        // Renvoyer ou annuler un dossier dont la convention est émise : ses liens et signatures en attente tombent.
        if matches!(b.vers.as_str(), etat::A_CORRIGER | etat::ANNULE) {
            let (eleve,): (Uuid,) = sqlx::query_as(
                "SELECT eleve_id FROM ent_stage WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(ecriture)?;
            let a = crate::ref_commun::Acteur {
                etablissement_id: etab,
                user_id: acteur,
                role,
            };
            crate::stages_convention::annuler_convention_tx(
                &mut tx,
                &a,
                id,
                eleve,
                motif.as_deref().unwrap_or("dossier repris"),
            )
            .await?;
            crate::stages_avenants::clore_avenants_tx(&mut tx, etab, id).await?;
        }
        let personne = personne_de(&mut tx, etab, acteur).await?;
        journaliser(
            &mut tx,
            etab,
            id,
            "transition",
            Some(&courant),
            Some(&b.vers),
            motif.as_deref(),
            personne,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            EV_TRANSITION,
            id,
            acteur,
            json!({ "stage_id": id, "de": courant, "vers": b.vers }),
        )
        .await?;
        let dto = charger(&mut tx, etab, id).await?;
        fin(tx).await?;
        Ok(dto)
    }
}
