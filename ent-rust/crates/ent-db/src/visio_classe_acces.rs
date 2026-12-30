//! Visio (socle 33), lots VI1, VI2 et VI5 : **qui peut entrer, avec quel rôle et à quel horaire**, lu à la date dans le
//! contexte de la salle (R-VI1, R-VI4). Aucune liste n'est recopiée. Toute personne qui n'est pas attendue reçoit
//! « introuvable » : on ne dit pas qu'une salle existe.

use crate::internat_nuit::{conflit, db};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Role;
use ent_visio::{Contexte, Qualite, RoleSalle};
use sqlx::PgConnection;
use uuid::Uuid;

/// Accès d'un compte à la salle d'un contexte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Acces {
    pub qualite: Qualite,
    pub role: RoleSalle,
    /// Horaire prévu ; `None` pour un contexte sans horaire propre (appel, permanence, instance, essai) : il vient de
    /// la session ouverte par l'hôte.
    pub horaire: Option<(DateTime<Utc>, DateTime<Utc>)>,
    /// Personnel responsable de la salle (l'hôte attendu), quand le contexte en désigne un.
    pub hote: Option<Uuid>,
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

pub(crate) fn est_personnel(role: &str) -> bool {
    Role::parse(role).is_some_and(|r| r.is_staff())
}

/// Élève (mineur ou majeur) d'un compte à la date.
pub(crate) async fn eleve_du_compte(
    c: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    jour: NaiveDate,
) -> Result<Option<(Uuid, Qualite)>, EntDbError> {
    let l: Option<(Uuid, Option<NaiveDate>)> = sqlx::query_as(
        "SELECT e.id, e.date_naissance FROM ent_eleve_compte k JOIN ent_eleve e ON e.id = k.eleve_id AND e.etablissement_id = k.etablissement_id \
          WHERE k.etablissement_id = $1 AND k.user_id = $2",
    )
    .bind(etab)
    .bind(user)
    .fetch_optional(c)
    .await
    .map_err(db)?;
    Ok(l.map(|(id, naissance)| (id, qualite_eleve(naissance, jour))))
}

/// Majeur à 18 ans révolus ; sans date de naissance, mineur (protection par défaut).
pub(crate) fn qualite_eleve(naissance: Option<NaiveDate>, jour: NaiveDate) -> Qualite {
    let majeur = naissance.is_some_and(|n| {
        let ans =
            jour.year() - n.year() - i32::from((jour.month(), jour.day()) < (n.month(), n.day()));
        ans >= 18
    });
    if majeur {
        Qualite::EleveMajeur
    } else {
        Qualite::Eleve
    }
}

/// Élève dans le public du cours à la date (ou, à défaut de cours, de la classe).
pub(crate) async fn eleve_du_public(
    c: &mut PgConnection,
    etab: Uuid,
    seance: Uuid,
    eleve: Uuid,
) -> Result<bool, EntDbError> {
    let (oui,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_edt_seance s WHERE s.etablissement_id = $1 AND s.id = $2 AND ( \
            EXISTS (SELECT 1 FROM ent_public_cours_jour(s.etablissement_id, s.jour, s.cours_id, NULL, $3) p WHERE s.cours_id IS NOT NULL) \
            OR (s.cours_id IS NULL AND s.classe_id IN (SELECT f.classe_id FROM ent_affectation f \
                  WHERE f.etablissement_id = $1 AND f.eleve_id = $3 AND f.date_debut <= s.jour \
                    AND (f.date_fin IS NULL OR f.date_fin >= s.jour)))))",
    )
    .bind(etab)
    .bind(seance)
    .bind(eleve)
    .fetch_one(c)
    .await
    .map_err(db)?;
    Ok(oui)
}

/// Séance d'emploi du temps : (jour, début, fin, professeur à la date).
pub(crate) async fn seance_visio(
    c: &mut PgConnection,
    etab: Uuid,
    seance: Uuid,
) -> Result<(NaiveDate, DateTime<Utc>, DateTime<Utc>, Uuid, String), EntDbError> {
    let l: Option<(NaiveDate, DateTime<Utc>, DateTime<Utc>, Uuid, String, String)> = sqlx::query_as(
        "SELECT s.jour, \
                COALESCE(s.debut_utc, (s.jour + s.heure_debut) AT TIME ZONE COALESCE(p.fuseau, 'Europe/Paris')), \
                COALESCE(s.fin_utc, (s.jour + s.heure_fin) AT TIME ZONE COALESCE(p.fuseau, 'Europe/Paris')), \
                COALESCE(s.remplacant_user_id, s.prof_user_id), s.etat, s.statut \
           FROM ent_edt_seance s LEFT JOIN ent_etablissement_parametre p ON p.etablissement_id = s.etablissement_id \
          WHERE s.etablissement_id = $1 AND s.id = $2",
    )
    .bind(etab)
    .bind(seance)
    .fetch_optional(c)
    .await
    .map_err(db)?;
    let (jour, debut, fin, hote, etat, statut) = l.ok_or_else(introuvable)?;
    if etat == "retiree" {
        return Err(introuvable());
    }
    Ok((
        jour,
        debut,
        fin,
        hote,
        if statut == "annulee" {
            "annulee".into()
        } else {
            etat
        },
    ))
}

fn seance_annulee(etat: &str) -> bool {
    matches!(etat, "annulee" | "deplacee" | "neutralisee" | "non_assuree")
}

impl PgEnt {
    /// Le droit `visio.animer` de l'acteur.
    pub(crate) async fn visio_peut_animer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<bool, EntDbError> {
        self.a_action_etablissement(etab, actor, role, ent_auth::Action::VisioAnimer)
            .await
    }

    /// L'accès de `actor` à la salle du contexte, à l'instant `maintenant`.
    pub(crate) async fn visio_classe_acces(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contexte: Contexte,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Acces, EntDbError> {
        let personnel = est_personnel(role);
        if personnel {
            self.fin_exiger(etab, actor, role, ent_auth::Action::VisioEntrer)
                .await?;
        }
        let animer = personnel && self.visio_peut_animer(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = domain_eleve::horloge::date_paris(maintenant);
        let acces = match contexte {
            Contexte::Seance => acces_seance(&mut tx, etab, actor, personnel, id).await?,
            Contexte::Rdv => acces_rdv(&mut tx, etab, actor, role, id).await?,
            Contexte::Reunion => acces_reunion(&mut tx, etab, actor, role, id).await?,
            Contexte::Conseil => acces_conseil(&mut tx, etab, actor, role, id, jour).await?,
            Contexte::Instance => acces_instance(&mut tx, etab, actor, animer, id, jour).await?,
            Contexte::Fil => acces_fil(&mut tx, etab, actor, role, id).await?,
            Contexte::Permanence => acces_permanence(&mut tx, etab, actor, role, id, jour).await?,
            Contexte::Essai => (id == actor).then_some(Acces {
                qualite: if personnel {
                    Qualite::Personnel
                } else if role == "parent" {
                    Qualite::Parent
                } else {
                    eleve_du_compte(&mut tx, etab, actor, jour)
                        .await?
                        .map(|(_, q)| q)
                        .unwrap_or(Qualite::Eleve)
                },
                role: if personnel {
                    RoleSalle::Hote
                } else {
                    RoleSalle::Participant
                },
                horaire: None,
                hote: Some(actor),
            }),
            // La continuité (VI6-VI7) ouvre ses salles dans son propre lot.
            Contexte::Continuite => None,
        };
        tx.commit().await.map_err(db)?;
        let acces = acces.ok_or_else(introuvable)?;
        // Un rôle d'hôte suppose le droit de tenir une salle (sauf salle d'essai et appel entre personnels).
        if matches!(acces.role, RoleSalle::Hote | RoleSalle::Cohote)
            && !animer
            && !matches!(contexte, Contexte::Essai | Contexte::Fil)
        {
            return Err(EntDbError::Forbidden);
        }
        Ok(acces)
    }
}

async fn acces_seance(
    c: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    personnel: bool,
    id: Uuid,
) -> Result<Option<Acces>, EntDbError> {
    let (jour, debut, fin, hote, etat) = seance_visio(c, etab, id).await?;
    let acces = |qualite, role| {
        Some(Acces {
            qualite,
            role,
            horaire: Some((debut, fin)),
            hote: Some(hote),
        })
    };
    let res = if personnel {
        if actor == hote {
            acces(Qualite::Personnel, RoleSalle::Hote)
        } else {
            // AESH affectée à un élève du public à la date (VIS-263) : co-participante de cet élève.
            let eleves: Vec<(Uuid,)> = sqlx::query_as(
                "SELECT eleve_id FROM ent_aesh_affectation WHERE etablissement_id = $1 AND aesh_user_id = $2 \
                   AND date_debut <= $3 AND (date_fin IS NULL OR date_fin >= $3)",
            )
            .bind(etab)
            .bind(actor)
            .bind(jour)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            let mut r = None;
            for (e,) in eleves {
                if eleve_du_public(c, etab, id, e).await? {
                    r = acces(Qualite::Personnel, RoleSalle::Participant);
                    break;
                }
            }
            r
        }
    } else {
        match eleve_du_compte(c, etab, actor, jour).await? {
            Some((eleve, q)) if eleve_du_public(c, etab, id, eleve).await? => {
                acces(q, RoleSalle::Participant)
            }
            _ => None,
        }
    };
    if res.is_some() && seance_annulee(&etat) {
        return Err(conflit("la séance est annulée"));
    }
    Ok(res)
}

/// CVI-17 : un responsable n'entre que si son lien avec l'élève est encore actif et sans interdiction **au moment
/// d'entrer** ; l'invitation a pu être posée avant la décision.
async fn parent_autorise(
    c: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    eleve: Option<Uuid>,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien_rubrique l WHERE l.rubrique = 'rendez_vous' \
           AND l.etablissement_id = $1 AND l.user_id = $2 AND l.eleve_id = $3)",
    )
    .bind(etab)
    .bind(actor)
    .bind(eleve)
    .fetch_one(c)
    .await
    .map_err(db)
}

async fn acces_rdv(
    c: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    role: &str,
    id: Uuid,
) -> Result<Option<Acces>, EntDbError> {
    let personnel = est_personnel(role);
    // Créneau de la rencontre parents-professeurs.
    type Creneau = (
        Uuid,
        Option<Uuid>,
        DateTime<Utc>,
        DateTime<Utc>,
        String,
        Option<Uuid>,
    );
    let creneau: Option<Creneau> = sqlx::query_as(
        "SELECT enseignant_user_id, reserve_par_user_id, debut, fin, statut, eleve_id FROM ent_creneau_rdv \
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    if let Some((hote, par, debut, fin, statut, eleve)) = creneau {
        if statut != "reserve" {
            return Ok(None);
        }
        let h = Some((debut, fin));
        return Ok(if actor == hote && personnel {
            Some(Acces {
                qualite: Qualite::Personnel,
                role: RoleSalle::Hote,
                horaire: h,
                hote: Some(hote),
            })
        } else if par == Some(actor)
            && role == "parent"
            && parent_autorise(c, etab, actor, eleve).await?
        {
            Some(Acces {
                qualite: Qualite::Parent,
                role: RoleSalle::Participant,
                horaire: h,
                hote: Some(hote),
            })
        } else {
            None
        });
    }
    // Rendez-vous de l'agenda (socle 19) en modalité visio.
    type RdvAgenda = (
        Uuid,
        Option<DateTime<Utc>>,
        Option<DateTime<Utc>>,
        String,
        String,
        Option<Uuid>,
    );
    let rdv: Option<RdvAgenda> = sqlx::query_as(
        "SELECT hote_user_id, debut, fin, modalite, statut, eleve_id FROM ent_agenda_rdv WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some((hote, Some(debut), Some(fin), modalite, statut, eleve)) = rdv else {
        return Ok(None);
    };
    if modalite != "visio" || statut != "confirme" {
        return Ok(None);
    }
    let h = Some((debut, fin));
    if actor == hote && personnel {
        return Ok(Some(Acces {
            qualite: Qualite::Personnel,
            role: RoleSalle::Hote,
            horaire: h,
            hote: Some(hote),
        }));
    }
    let part: Option<(String,)> = sqlx::query_as(
        "SELECT role FROM ent_agenda_rdv_participant WHERE etablissement_id = $1 AND rdv_id = $2 AND user_id = $3 \
           AND retire_le IS NULL AND NOT informe_seulement",
    )
    .bind(etab)
    .bind(id)
    .bind(actor)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some((r,)) = part else { return Ok(None) };
    let qualite = match r.as_str() {
        "responsable" if role == "parent" => {
            if !parent_autorise(c, etab, actor, eleve).await? {
                return Ok(None);
            }
            Qualite::Parent
        }
        "eleve" => {
            match eleve_du_compte(c, etab, actor, domain_eleve::horloge::date_paris(debut)).await? {
                Some((_, q)) => q,
                None => return Ok(None),
            }
        }
        "collegue" if personnel => Qualite::Personnel,
        _ => return Ok(None),
    };
    Ok(Some(Acces {
        qualite,
        role: RoleSalle::Participant,
        horaire: h,
        hote: Some(hote),
    }))
}

/// Réunion d'équipe autour d'un élève (`ent_inc_reunion`, socle 35) : durée de principe d'une heure et demie.
async fn acces_reunion(
    c: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    role: &str,
    id: Uuid,
) -> Result<Option<Acces>, EntDbError> {
    let l: Option<(Uuid, Option<DateTime<Utc>>, String, Option<Uuid>)> = sqlx::query_as(
        "SELECT r.cree_par, (r.jour + r.heure) AT TIME ZONE COALESCE(p.fuseau, 'Europe/Paris'), r.statut, r.eleve_id \
           FROM ent_inc_reunion r LEFT JOIN ent_etablissement_parametre p ON p.etablissement_id = r.etablissement_id \
          WHERE r.etablissement_id = $1 AND r.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some((hote, debut, statut, eleve)) = l else {
        return Ok(None);
    };
    let part: Option<(String,)> = sqlx::query_as(
        "SELECT p.qualite FROM ent_inc_reunion_participant p \
           LEFT JOIN ent_agent a ON a.etablissement_id = p.etablissement_id AND a.id = p.agent_id \
           LEFT JOIN ent_personne pe ON pe.etablissement_id = a.etablissement_id AND pe.id = a.personne_id \
          WHERE p.etablissement_id = $1 AND p.reunion_id = $2 AND p.retire_le IS NULL AND (p.user_id = $3 OR pe.user_id = $3) LIMIT 1",
    )
    .bind(etab)
    .bind(id)
    .bind(actor)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let hote_acteur = actor == hote && est_personnel(role);
    if part.is_none() && !hote_acteur {
        return Ok(None);
    }
    if role == "parent" && !parent_autorise(c, etab, actor, eleve).await? {
        return Ok(None);
    }
    if statut != "planifiee" {
        return Err(conflit("la réunion n'est pas prévue"));
    }
    let Some(debut) = debut else {
        return Err(conflit("la réunion n'a pas d'heure"));
    };
    let h = Some((debut, debut + Duration::minutes(90)));
    let qualite = if est_personnel(role) {
        Qualite::Personnel
    } else if role == "parent" {
        Qualite::Parent
    } else {
        eleve_du_compte(c, etab, actor, domain_eleve::horloge::date_paris(debut))
            .await?
            .map(|(_, q)| q)
            .unwrap_or(Qualite::Eleve)
    };
    let role_salle = if hote_acteur {
        RoleSalle::Hote
    } else {
        RoleSalle::Participant
    };
    Ok(Some(Acces {
        qualite,
        role: role_salle,
        horaire: h,
        hote: Some(hote),
    }))
}

/// Conseil de classe (socle 23) : président hôte, secrétaire co-hôte, membres convoqués à la date.
async fn acces_conseil(
    c: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    role: &str,
    id: Uuid,
    jour: NaiveDate,
) -> Result<Option<Acces>, EntDbError> {
    let l: Option<(Uuid, Option<Uuid>, DateTime<Utc>, Option<DateTime<Utc>>, String)> = sqlx::query_as(
        "SELECT president_user_id, secretaire_user_id, debut, fin, etat FROM cns_conseil WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some((president, secretaire, debut, fin, etat)) = l else {
        return Ok(None);
    };
    let (convoque,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM cns_participant WHERE etablissement_id = $1 AND conseil_id = $2 AND user_id = $3)",
    )
    .bind(etab)
    .bind(id)
    .bind(actor)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let role_salle = if actor == president {
        RoleSalle::Hote
    } else if secretaire == Some(actor) {
        RoleSalle::Cohote
    } else if convoque {
        RoleSalle::Participant
    } else {
        return Ok(None);
    };
    if etat == "annule" {
        return Err(conflit("le conseil est annulé"));
    }
    let qualite = if est_personnel(role) {
        Qualite::Personnel
    } else if role == "parent" {
        Qualite::Parent
    } else {
        eleve_du_compte(c, etab, actor, jour)
            .await?
            .map(|(_, q)| q)
            .unwrap_or(Qualite::Eleve)
    };
    let fin = fin.unwrap_or(debut + Duration::hours(2));
    Ok(Some(Acces {
        qualite,
        role: role_salle,
        horaire: Some((debut, fin)),
        hote: Some(president),
    }))
}

/// Instance (socle 46) : les titulaires d'un mandat à la date ; la direction qui anime l'ouvre.
async fn acces_instance(
    c: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    animer: bool,
    id: Uuid,
    jour: NaiveDate,
) -> Result<Option<Acces>, EntDbError> {
    let l: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT cree_par, etat FROM ent_instance WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some((cree_par, etat)) = l else {
        return Ok(None);
    };
    let (membre,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_mandat m JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.id = m.personne_id \
          WHERE m.etablissement_id = $1 AND m.instance_id = $2 AND p.user_id = $3 AND m.clos_le IS NULL AND m.du <= $4 \
            AND (m.au_prevu IS NULL OR m.au_prevu >= $4))",
    )
    .bind(etab)
    .bind(id)
    .bind(actor)
    .bind(jour)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let role_salle = if actor == cree_par && animer {
        RoleSalle::Hote
    } else if membre {
        RoleSalle::Participant
    } else {
        return Ok(None);
    };
    if etat != "active" {
        return Err(conflit("l'instance n'est pas active"));
    }
    let (roles,): (Option<String>,) = sqlx::query_as(
        "SELECT (SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 LIMIT 1)",
    )
    .bind(etab)
    .bind(actor)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let qualite = match roles.as_deref() {
        Some(r) if est_personnel(r) => Qualite::Personnel,
        Some("parent") => Qualite::Parent,
        _ => eleve_du_compte(c, etab, actor, jour)
            .await?
            .map(|(_, q)| q)
            .unwrap_or(Qualite::Eleve),
    };
    Ok(Some(Acces {
        qualite,
        role: role_salle,
        horaire: None,
        hote: Some(cree_par),
    }))
}

/// Appel depuis une conversation entre personnels : membres présents seulement, familles et élèves jamais.
async fn acces_fil(
    c: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    role: &str,
    id: Uuid,
) -> Result<Option<Acces>, EntDbError> {
    if !est_personnel(role) {
        return Ok(None);
    }
    let (visible,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_col_visibles($1, $2, $3) v WHERE v.conv_id = $4)",
    )
    .bind(etab)
    .bind(actor)
    .bind(role)
    .bind(id)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    Ok(visible.then_some(Acces {
        qualite: Qualite::Personnel,
        role: RoleSalle::Participant,
        horaire: None,
        hote: None,
    }))
}

/// Permanence d'une boîte de service : membres désignés (hôtes), et personne ayant un fil ouvert avec la boîte.
async fn acces_permanence(
    c: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    role: &str,
    id: Uuid,
    jour: NaiveDate,
) -> Result<Option<Acces>, EntDbError> {
    let (membre,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_msg_boite_designation d JOIN ent_personne p ON p.etablissement_id = d.etablissement_id AND p.id = d.personne_id \
           JOIN ent_msg_boite b ON b.etablissement_id = d.etablissement_id AND b.id = d.boite_id AND b.actif \
          WHERE d.etablissement_id = $1 AND d.boite_id = $2 AND p.user_id = $3 AND d.du <= $4 AND (d.au IS NULL OR d.au >= $4))",
    )
    .bind(etab)
    .bind(id)
    .bind(actor)
    .bind(jour)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if membre {
        return Ok(Some(Acces {
            qualite: Qualite::Personnel,
            role: RoleSalle::Hote,
            horaire: None,
            hote: Some(actor),
        }));
    }
    if !crate::msg_m3::fil_ouvert_avec_boite(c, etab, id, actor).await? {
        return Ok(None);
    }
    let qualite = match eleve_du_compte(c, etab, actor, jour).await? {
        _ if est_personnel(role) => Qualite::Personnel,
        Some((_, q)) => q,
        None => Qualite::Parent,
    };
    Ok(Some(Acces {
        qualite,
        role: RoleSalle::Participant,
        horaire: None,
        hote: None,
    }))
}
