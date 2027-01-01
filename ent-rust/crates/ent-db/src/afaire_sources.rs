//! Socle 29, lot P2 : ce que chaque brique propriétaire sait dire de ses tâches (`taches_ouvertes`,
//! `docs/socles/29_PORTAILS.md` §6.3, §8.1).
//!
//! Chaque fonction **relit la source de vérité** (absence, carnet, document, protection) et résout
//! les destinataires **au moment de l'appel** : c'est ce qui sert au rapprochement (§8.10), à la
//! réaction aux événements et à la revérification à l'affichage (R-PO3). Le 29 ne copie rien : le
//! titre est composé depuis un gabarit déclaré.
//!
//! Destinataires (R-PO8, §8.8) :
//! * élève **majeur** : ses tâches de décision sont les siennes (son compte), plus celles des parents ;
//! * responsable : lien **actif** (non suspendu, dates valides), titulaire de l'**autorité parentale**
//!   et porteur du droit concerné ; un responsable sans exercice n'a **aucune** tâche de décision ;
//! * aucun destinataire actif : la file de repli de la nature (R-PO9).

use crate::accords_verifier::condition_droit_lien;
use crate::afaire::{
    fin_de_journee, nature, ActionDeclaree, Destinataire, Var, FILE_ABSENCES_PERSONNEL,
    FILE_REMPLACEMENTS, FILE_ANNEE_DIRECTION, FILE_ECHEANCES_BATIMENT, FILE_ECHEANCES_RH, FILE_COMPTA_BAP,
    FILE_COMPTA_BAP_DIRECTION, FILE_JUSTIFICATIFS, FILE_FACTURATION, FILE_PROTECTIONS,
    FILE_VOYAGES_DIRECTION,
};
use crate::service::EntDbError;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use sqlx::{PgConnection, Row};
use std::collections::HashMap;
use uuid::Uuid;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

/// Une tâche telle que le propriétaire la dit **à cet instant**.
#[derive(Clone, Debug)]
pub struct TacheSource {
    pub objet_id: Uuid,
    pub eleve_id: Option<Uuid>,
    pub valeurs: Vec<(Var, String)>,
    /// Vide : file de repli de la nature.
    pub destinataires: Vec<Destinataire>,
    pub echeance_le: Option<DateTime<Utc>>,
}

/// Droit du lien exigé pour recevoir une tâche de décision.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ExigenceLien {
    /// Autorité parentale + droit de justifier une absence.
    Justifier,
    /// Autorité parentale + droit de voir la vie scolaire et de justifier (signature du carnet, M0a).
    SignerCarnet,
    /// Autorité parentale seule (documents à signer).
    Autorite,
    /// Autorité parentale, hors « ne pas solliciter » (rencontres : même vue que le propriétaire, §19).
    Sollicitable,
}

/// Identifiant stable d'un couple (objet du propriétaire, élève) : une même démarche par enfant
/// (une autorisation ou un rendez-vous se demande par enfant, jamais pour « la famille »).
pub fn objet_paire(tag: &str, a: Uuid, b: Uuid, version: i32) -> Uuid {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(b"afaire.paire|");
    h.update(tag.as_bytes());
    h.update(b"|");
    h.update(a.as_bytes());
    h.update(b.as_bytes());
    h.update(version.to_be_bytes());
    let d = h.finalize();
    let mut o = [0u8; 16];
    o.copy_from_slice(&d[..16]);
    o[6] = (o[6] & 0x0f) | 0x80;
    o[8] = (o[8] & 0x3f) | 0x80;
    Uuid::from_bytes(o)
}

/// Élèves majeurs parmi ceux-ci (la décision bascule vers eux, §8.8).
async fn majeurs_parmi(
    conn: &mut PgConnection,
    etab: Uuid,
    eleves: &[Uuid],
) -> Result<std::collections::HashSet<Uuid>, EntDbError> {
    let rows = sqlx::query(
        "SELECT e.id FROM ent_eleve e
          WHERE e.etablissement_id = $1 AND e.id = ANY($2)
            AND e.date_naissance IS NOT NULL
            AND ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab($1))",
    )
    .bind(etab)
    .bind(eleves)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(rows.into_iter().map(|r| r.get(0)).collect())
}

/// Un formulaire publié, à traiter pour un élève de son audience, sans aucune réponse encore
/// (quel que soit le signataire : « un seul titulaire suffit »).
struct FormulaireAFaire {
    objet: Uuid,
    eleve: Uuid,
    prenom: String,
    formulaire: Uuid,
    titre: String,
    texte: String,
}

async fn formulaires_a_faire(
    conn: &mut PgConnection,
    etab: Uuid,
    objets: Option<&[Uuid]>,
) -> Result<Vec<FormulaireAFaire>, EntDbError> {
    let formulaires = sqlx::query(
        "SELECT id, version, audience, cible_ids, titre, texte FROM ent_formulaire
          WHERE etablissement_id = $1 AND statut = 'publie'
          ORDER BY publie_le DESC, id LIMIT 200",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut out = Vec::new();
    for f in formulaires {
        let (id, version, audience, cibles, titre, texte): (
            Uuid,
            i32,
            String,
            Vec<Uuid>,
            String,
            String,
        ) = (f.get(0), f.get(1), f.get(2), f.get(3), f.get(4), f.get(5));
        let eleves: Vec<Uuid> = crate::campagnes::eleves_de_audience(
            conn,
            etab,
            &audience,
            &cibles,
            domain_eleve::horloge::jour_paris(),
        )
        .await?
        .into_iter()
        .filter(|e| objets.is_none_or(|o| o.contains(&objet_paire("form", id, *e, version))))
        .collect();
        if eleves.is_empty() {
            continue;
        }
        let repondus: std::collections::HashSet<Uuid> = sqlx::query(
            "SELECT DISTINCT eleve_id FROM ent_formulaire_reponse
              WHERE etablissement_id = $1 AND formulaire_id = $2 AND eleve_id = ANY($3)",
        )
        .bind(etab)
        .bind(id)
        .bind(&eleves)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?
        .into_iter()
        .map(|r| r.get(0))
        .collect();
        let prenoms: HashMap<Uuid, String> = sqlx::query(
            "SELECT id, prenom FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(&eleves)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?
        .into_iter()
        .map(|r| (r.get(0), r.get(1)))
        .collect();
        for e in eleves {
            if repondus.contains(&e) {
                continue;
            }
            let Some(prenom) = prenoms.get(&e) else {
                continue;
            };
            out.push(FormulaireAFaire {
                objet: objet_paire("form", id, e, version),
                eleve: e,
                prenom: prenom.clone(),
                formulaire: id,
                titre: titre.clone(),
                texte: texte.clone(),
            });
        }
    }
    Ok(out)
}

/// Formulaire et enfant d'une tâche `form.repondre` (revérifié à l'exécution, jamais déduit du client).
pub(crate) async fn formulaire_de_tache(
    conn: &mut PgConnection,
    etab: Uuid,
    objet: Uuid,
) -> Result<Option<(Uuid, Uuid)>, EntDbError> {
    Ok(formulaires_a_faire(conn, etab, Some(&[objet]))
        .await?
        .into_iter()
        .next()
        .map(|f| (f.formulaire, f.eleve)))
}

/// Formulaires du moteur (socle 18) sans réponse : mêmes répondants que les avis (`frm_avis`). « Un seul titulaire
/// suffit » ferme la tâche de tous ; sinon chaque répondant a la sienne. Les sondages anonymes sont laissés aux avis :
/// une tâche nommée par enfant dirait qui n'a pas participé.
async fn formulaires_moteur_a_faire(
    conn: &mut PgConnection,
    etab: Uuid,
    objets: Option<&[Uuid]>,
) -> Result<Vec<TacheSource>, EntDbError> {
    let lignes: Vec<(Uuid, String, Uuid, Uuid, String, Option<DateTime<Utc>>)> = sqlx::query_as(
        "WITH cibles AS (
            SELECT f.id AS formulaire_id, f.unite, f.echeance, c.eleve_id, e.prenom,
                   ent_eleve_decide_seul($1, c.eleve_id) AS seul
              FROM ent_frm_formulaire f
              JOIN ent_frm_cible c ON c.etablissement_id = f.etablissement_id AND c.formulaire_id = f.id AND c.retire_le IS NULL
              JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
             WHERE f.etablissement_id = $1 AND f.statut = 'publie' AND f.confidentialite <> 'anonyme'
               AND (f.ouverture IS NULL OR f.ouverture <= now()) AND (f.echeance IS NULL OR f.echeance > now())
               AND (e.date_sortie IS NULL OR e.date_sortie > ent_aujourdhui_etab($1))
         ), repondants AS (
            SELECT l.user_id, c.* FROM cibles c
              JOIN ent_eleve_lien_famille l ON l.etablissement_id = $1 AND l.eleve_id = c.eleve_id AND l.autorite_parentale
             WHERE c.unite <> 'eleve_lui_meme' AND NOT c.seul AND l.user_id IS NOT NULL
               AND NOT EXISTS (SELECT 1 FROM ent_personne_reserve n
                                WHERE n.etablissement_id = $1 AND n.personne_id = l.personne_id AND n.ne_pas_solliciter)
            UNION
            SELECT k.user_id, c.* FROM cibles c
              JOIN ent_eleve_compte k ON k.etablissement_id = $1 AND k.eleve_id = c.eleve_id
             WHERE c.unite = 'eleve_lui_meme' OR c.seul
         )
         SELECT r.formulaire_id, r.unite, r.eleve_id, r.user_id, r.prenom, r.echeance FROM repondants r
          WHERE NOT EXISTS (SELECT 1 FROM ent_frm_soumission s
                  WHERE s.etablissement_id = $1 AND s.formulaire_id = r.formulaire_id AND s.statut = 'envoyee'
                    AND (r.unite IN ('personne', 'foyer') OR s.eleve_id = r.eleve_id)
                    AND (r.unite = 'eleve_un_titulaire' OR s.repondant_user_id = r.user_id))
          ORDER BY r.formulaire_id, r.prenom, r.eleve_id, r.user_id",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut out: Vec<TacheSource> = Vec::new();
    let mut rang: HashMap<Uuid, usize> = HashMap::new();
    for (formulaire, unite, eleve, user, prenom, echeance) in lignes {
        let objet = match unite.as_str() {
            "eleve_un_titulaire" => objet_paire("frm", formulaire, eleve, 0),
            "personne" | "foyer" => objet_paire("frm.u", formulaire, user, 0),
            _ => objet_paire("frm.u", objet_paire("frm", formulaire, eleve, 0), user, 0),
        };
        if objets.is_some_and(|o| !o.contains(&objet)) {
            continue;
        }
        let i = *rang.entry(objet).or_insert_with(|| {
            out.push(TacheSource {
                objet_id: objet,
                eleve_id: Some(eleve),
                valeurs: vec![(Var::Prenom, prenom)],
                destinataires: Vec::new(),
                echeance_le: echeance,
            });
            out.len() - 1
        });
        let d = Destinataire::Compte(user);
        if !out[i].destinataires.contains(&d) {
            out[i].destinataires.push(d);
        }
    }
    Ok(out)
}

/// Autorisations et consentements du socle 18 (FO1) qu'aucun décideur n'a encore tranchés. Règle « un » : une réponse
/// d'un titulaire suffit ; règles « tous » et « élève et titulaires » : chaque titulaire a la sienne.
async fn accords_a_faire(
    conn: &mut PgConnection,
    etab: Uuid,
    objets: Option<&[Uuid]>,
) -> Result<Vec<TacheSource>, EntDbError> {
    // L'accord annuel d'une année passée n'est plus une réponse (même règle que `accords::decision_expiree`) ; un refus ou
    // un retrait protège toujours. Une décision prise en août vaut pour l'année qui commence.
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    let annee = if jour.month() >= 9 { jour.year() } else { jour.year() - 1 };
    let debut = NaiveDate::from_ymd_opt(annee, 8, 1).unwrap_or(jour);
    let cas: Vec<(Uuid, String, Uuid, String, Option<String>, String)> = sqlx::query_as(
        "SELECT o.id, o.regle, e.id, e.prenom, o.droit_lien_code, o.validite
           FROM ent_acc_objet o
           JOIN ent_eleve e ON e.etablissement_id = o.etablissement_id
                AND (e.date_sortie IS NULL OR e.date_sortie > $2)
          WHERE o.etablissement_id = $1 AND o.actif AND o.sujet_type = 'eleve'
            AND o.nature IN ('autorisation', 'consentement') AND o.regle IN ('un', 'tous', 'eleve_et_titulaires')
            AND (o.valide_jusqu_au IS NULL OR o.valide_jusqu_au >= $2)
            AND (o.validite <> 'evenement' OR o.evenement_fin IS NULL OR o.evenement_fin > now())
            AND EXISTS (SELECT 1 FROM ent_acc_version v
                          JOIN ent_acc_version_usage vu ON vu.etablissement_id = v.etablissement_id AND vu.version_id = v.id
                          JOIN ent_acc_usage u ON u.etablissement_id = vu.etablissement_id AND u.id = vu.usage_id
                         WHERE v.etablissement_id = o.etablissement_id AND v.objet_id = o.id
                           AND v.publiee_le IS NOT NULL AND NOT u.mission)
            AND (o.regle <> 'un' OR NOT EXISTS (SELECT 1 FROM ent_acc_decision x
                   WHERE x.etablissement_id = o.etablissement_id AND x.objet_id = o.id AND x.sujet_eleve_id = e.id
                     AND x.decision <> 'annulee_par_etablissement' AND x.qualite <> 'eleve_avis'
                     AND NOT (x.decision = 'accorde' AND o.validite = 'annee_scolaire'
                              AND ent_aujourdhui_etab($1, x.decide_le) < $3)))
          ORDER BY o.libelle, e.prenom, e.id",
    )
    .bind(etab)
    .bind(jour)
    .bind(debut)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    if cas.is_empty() {
        return Ok(Vec::new());
    }
    let mut eleves: Vec<Uuid> = cas.iter().map(|c| c.2).collect();
    eleves.sort();
    eleves.dedup();
    let dest = destinataires_decision(conn, etab, &eleves, ExigenceLien::Sollicitable).await?;
    // Un titulaire à qui ce droit n'est pas ouvert ne pourrait pas répondre : pas de tâche sans issue.
    let mut autorises: HashMap<String, std::collections::HashSet<(Uuid, Uuid)>> = HashMap::new();
    for code in cas.iter().filter_map(|c| c.4.as_deref()) {
        if autorises.contains_key(code) {
            continue;
        }
        let cond = condition_droit_lien(Some(code));
        let l: Vec<(Uuid, Uuid)> = sqlx::query_as(&format!(
            "SELECT l.eleve_id, l.personne_id FROM ent_eleve_lien_famille l
              WHERE l.etablissement_id = $1 AND l.eleve_id = ANY($2) AND l.personne_id IS NOT NULL
                AND l.autorite_parentale AND {cond}"
        ))
        .bind(etab)
        .bind(&eleves)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        autorises.insert(code.to_string(), l.into_iter().collect());
    }
    // Qui a déjà répondu, par personne ou par compte (règles à plusieurs signataires).
    let repondus: Vec<(Uuid, Uuid, Uuid, Option<Uuid>)> = sqlx::query_as(
        "SELECT x.objet_id, x.sujet_eleve_id, x.decideur_user_id, p.id
           FROM ent_acc_decision x
           JOIN ent_acc_objet o ON o.etablissement_id = x.etablissement_id AND o.id = x.objet_id
           LEFT JOIN ent_personne p ON p.etablissement_id = x.etablissement_id AND p.user_id = x.decideur_user_id
                AND p.fusionnee_dans IS NULL
          WHERE x.etablissement_id = $1 AND x.sujet_eleve_id = ANY($2) AND x.decision <> 'annulee_par_etablissement'
            AND NOT (x.decision = 'accorde' AND o.validite = 'annee_scolaire' AND ent_aujourdhui_etab($1, x.decide_le) < $3)",
    )
    .bind(etab)
    .bind(&eleves)
    .bind(debut)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut out = Vec::new();
    for (accord, regle, eleve, prenom, droit, validite) in cas {
        let mut tous = dest.get(&eleve).cloned().unwrap_or_default();
        if let Some(ok) = droit.as_ref().and_then(|c| autorises.get(c)) {
            tous.retain(|d| !matches!(d, Destinataire::Personne(p) if !ok.contains(&(eleve, *p))));
        }
        if tous.is_empty() {
            continue;
        }
        // Un accord annuel se redemande chaque année : une tâche neuve, pas celle de l'an dernier.
        let tour = if validite == "annee_scolaire" { annee } else { 0 };
        let lignes: Vec<(Uuid, Vec<Destinataire>)> = if regle == "un" {
            vec![(objet_paire("acc", accord, eleve, tour), tous)]
        } else {
            tous.into_iter()
                .filter(|d| {
                    !repondus.iter().any(|(o, e, compte, personne)| {
                        *o == accord
                            && *e == eleve
                            && match d {
                                Destinataire::Personne(p) => *personne == Some(*p),
                                Destinataire::Compte(u) => *compte == *u,
                                _ => false,
                            }
                    })
                })
                .map(|d| {
                    let qui = match &d {
                        Destinataire::Personne(i) | Destinataire::Compte(i) => *i,
                        _ => Uuid::nil(),
                    };
                    (objet_paire("acc.u", objet_paire("acc", accord, eleve, tour), qui, 0), vec![d])
                })
                .collect()
        };
        for (objet, destinataires) in lignes {
            if objets.is_some_and(|o| !o.contains(&objet)) {
                continue;
            }
            out.push(TacheSource {
                objet_id: objet,
                eleve_id: Some(eleve),
                valeurs: vec![(Var::Prenom, prenom.clone())],
                destinataires,
                echeance_le: None,
            });
        }
    }
    Ok(out)
}

fn jour_fr(d: NaiveDate) -> String {
    d.format("%d/%m").to_string()
}

/// Destinataires de décision de chaque élève : élève majeur (son compte) ou responsables habilités.
pub(crate) async fn destinataires_decision(
    conn: &mut PgConnection,
    etab: Uuid,
    eleves: &[Uuid],
    exigence: ExigenceLien,
) -> Result<HashMap<Uuid, Vec<Destinataire>>, EntDbError> {
    let mut out: HashMap<Uuid, Vec<Destinataire>> = HashMap::new();
    if eleves.is_empty() {
        return Ok(out);
    }
    let filtre = match exigence {
        ExigenceLien::Justifier => "AND l.autorite_parentale AND l.peut_justifier_absence",
        ExigenceLien::SignerCarnet => {
            "AND l.autorite_parentale AND l.peut_voir_vs AND l.peut_justifier_absence"
        }
        ExigenceLien::Autorite | ExigenceLien::Sollicitable => "AND l.autorite_parentale",
    };
    let vue = match exigence {
        ExigenceLien::Sollicitable => "ent_eleve_lien_famille_sollicitable",
        _ => "ent_eleve_lien_famille",
    };
    // Élèves majeurs : la décision bascule vers l'élève (§8.8).
    let majeurs = sqlx::query(
        "SELECT e.id, c.user_id
           FROM ent_eleve e
           LEFT JOIN ent_eleve_compte c ON c.etablissement_id = e.etablissement_id AND c.eleve_id = e.id
          WHERE e.etablissement_id = $1 AND e.id = ANY($2)
            AND e.date_naissance IS NOT NULL
            AND ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab($1))",
    )
    .bind(etab)
    .bind(eleves)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut est_majeur: HashMap<Uuid, Option<Uuid>> = HashMap::new();
    for r in majeurs {
        est_majeur.insert(r.get(0), r.get(1));
    }
    let sql = format!(
        "SELECT l.eleve_id, l.personne_id
           FROM {vue} l
          WHERE l.etablissement_id = $1 AND l.eleve_id = ANY($2) AND l.personne_id IS NOT NULL {filtre}
          ORDER BY l.eleve_id, l.personne_id"
    );
    let liens = sqlx::query(&sql)
        .bind(etab)
        .bind(eleves)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    let mut resp: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for r in liens {
        resp.entry(r.get(0)).or_default().push(r.get(1));
    }
    for e in eleves {
        let dests = match est_majeur.get(e) {
            Some(Some(user)) => vec![Destinataire::Compte(*user)],
            // Majeur sans compte : personne à solliciter, la file de repli s'en charge (R-PO9).
            Some(None) => vec![],
            None => resp
                .get(e)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(Destinataire::Personne)
                .collect(),
        };
        out.insert(*e, dests);
    }
    Ok(out)
}

/// Absences d'élèves encore sans motif (à justifier) ou avec un justificatif soumis (à trancher).
async fn absences(
    conn: &mut PgConnection,
    etab: Uuid,
    soumis: bool,
    objets: Option<&[Uuid]>,
) -> Result<Vec<(Uuid, Uuid, String, NaiveDate, NaiveDate)>, EntDbError> {
    // Un motif arrive par l'ancienne voie (`motif_justif`) ou comme justificatif d'un épisode.
    const JUSTIFICATIF: &str = "EXISTS (SELECT 1 FROM ent_asd_absence x
            JOIN ent_asd_justificatif j ON j.etablissement_id = x.etablissement_id AND j.absence_id = x.id
           WHERE x.etablissement_id = a.etablissement_id AND x.absence_legacy_id = a.id AND j.presente <> 'retire')";
    let motif = if soumis {
        format!("(a.motif_justif IS NOT NULL OR {JUSTIFICATIF})")
    } else {
        format!("a.motif_justif IS NULL AND NOT {JUSTIFICATIF}")
    };
    let sql = format!(
        "SELECT a.id, a.eleve_id, e.prenom, a.debut, a.fin
           FROM ent_absence a
           JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
          WHERE a.etablissement_id = $1 AND a.statut = 'a_traiter' AND {motif}
            AND ($2::uuid[] IS NULL OR a.id = ANY($2))
          ORDER BY a.debut, a.id"
    );
    let rows = sqlx::query(&sql)
        .bind(etab)
        .bind(objets)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4)))
        .collect())
}

/// Demandes de pièces ouvertes (élève ou parent). Une pièce déjà déposée et en cours de contrôle ne laisse rien à
/// faire ; refusée ou écartée par l'analyse, la tâche revient.
async fn pieces_a_deposer(
    conn: &mut PgConnection,
    etab: Uuid,
    objets: Option<&[Uuid]>,
) -> Result<Vec<TacheSource>, EntDbError> {
    let rows = sqlx::query(
        "SELECT d.id, d.eleve_id, d.personne_id, d.echeance, COALESCE(e.prenom, p.prenom, '')
           FROM ent_doc_piece_demande d
           LEFT JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
           LEFT JOIN ent_personne p ON p.etablissement_id = d.etablissement_id AND p.id = d.personne_id
          WHERE d.etablissement_id = $1 AND d.etat = 'ouverte' AND d.agent_id IS NULL
            AND COALESCE((SELECT x.etat FROM ent_doc_piece x
                           WHERE x.etablissement_id = d.etablissement_id AND x.demande_id = d.id
                           ORDER BY x.deposee_le DESC, x.id LIMIT 1), '') NOT IN ('en_quarantaine', 'recue')
            AND ($2::uuid[] IS NULL OR d.id = ANY($2))
          ORDER BY d.cree_le, d.id",
    )
    .bind(etab)
    .bind(objets)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let lignes: Vec<(Uuid, Option<Uuid>, Option<Uuid>, Option<NaiveDate>, String)> = rows
        .into_iter()
        .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4)))
        .collect();
    let eleves: Vec<Uuid> = lignes.iter().filter_map(|l| l.1).collect();
    let dest = destinataires_decision(conn, etab, &eleves, ExigenceLien::Autorite).await?;
    let mut out = Vec::new();
    for (id, eleve, personne, echeance, prenom) in lignes {
        let echeance_le = match echeance {
            Some(j) => Some(fin_de_journee(conn, etab, j).await?),
            None => None,
        };
        let destinataires = match (eleve, personne) {
            (Some(e), _) => dest.get(&e).cloned().unwrap_or_default(),
            (None, Some(p)) => vec![Destinataire::Personne(p)],
            (None, None) => continue,
        };
        out.push(TacheSource {
            objet_id: id,
            eleve_id: eleve,
            valeurs: vec![(Var::Prenom, prenom)],
            destinataires,
            echeance_le,
        });
    }
    Ok(out)
}

/// Tâches ouvertes d'une nature **dérivée d'une lecture SQL** (toutes sauf l'appel, qui dépend du
/// service de vie scolaire). `objets` restreint la lecture (revérification, réaction à un événement).
pub async fn taches_ouvertes_sql(
    conn: &mut PgConnection,
    etab: Uuid,
    nature_code: &str,
    objets: Option<&[Uuid]>,
) -> Result<Vec<TacheSource>, EntDbError> {
    match nature_code {
        "vs.justifier_absence" => {
            let abs = absences(conn, etab, false, objets).await?;
            let eleves: Vec<Uuid> = abs.iter().map(|a| a.1).collect();
            let dest = destinataires_decision(conn, etab, &eleves, ExigenceLien::Justifier).await?;
            let mut out = Vec::new();
            for (id, eleve, prenom, debut, fin) in abs {
                let jours = if fin > debut {
                    format!("{} au {}", jour_fr(debut), jour_fr(fin))
                } else {
                    jour_fr(debut)
                };
                out.push(TacheSource {
                    objet_id: id,
                    eleve_id: Some(eleve),
                    valeurs: vec![(Var::Prenom, prenom), (Var::Date, jours)],
                    destinataires: dest.get(&eleve).cloned().unwrap_or_default(),
                    echeance_le: Some(
                        fin_de_journee(conn, etab, fin + chrono::Duration::days(3)).await?,
                    ),
                });
            }
            Ok(out)
        }
        "vs.trancher_justificatif" => {
            let abs = absences(conn, etab, true, objets).await?;
            Ok(abs
                .into_iter()
                .map(|(id, eleve, prenom, debut, _)| TacheSource {
                    objet_id: id,
                    eleve_id: Some(eleve),
                    valeurs: vec![(Var::Prenom, prenom), (Var::Date, jour_fr(debut))],
                    destinataires: vec![Destinataire::File(FILE_JUSTIFICATIFS.into())],
                    echeance_le: None,
                })
                .collect())
        }
        "vs.signer_carnet" => {
            let rows = sqlx::query(
                "SELECT c.id, c.eleve_id, e.prenom, c.date_entree
                   FROM ent_carnet_entree c
                   JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
                  WHERE c.etablissement_id = $1 AND c.visible_famille AND c.signe_at IS NULL
                    AND ($2::uuid[] IS NULL OR c.id = ANY($2))
                  ORDER BY c.date_entree, c.id",
            )
            .bind(etab)
            .bind(objets)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            let lignes: Vec<(Uuid, Uuid, String, NaiveDate)> = rows
                .into_iter()
                .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3)))
                .collect();
            let eleves: Vec<Uuid> = lignes.iter().map(|l| l.1).collect();
            let dest =
                destinataires_decision(conn, etab, &eleves, ExigenceLien::SignerCarnet).await?;
            let mut out = Vec::new();
            for (id, eleve, prenom, date) in lignes {
                out.push(TacheSource {
                    objet_id: id,
                    eleve_id: Some(eleve),
                    valeurs: vec![(Var::Prenom, prenom), (Var::Date, jour_fr(date))],
                    destinataires: dest.get(&eleve).cloned().unwrap_or_default(),
                    echeance_le: Some(
                        fin_de_journee(conn, etab, date + chrono::Duration::days(7)).await?,
                    ),
                });
            }
            Ok(out)
        }
        "doc.signer" => {
            let rows = sqlx::query(
                "SELECT d.id, d.eleve_id, e.prenom, d.echeance
                   FROM ent_doc_a_signer d
                   JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
                  WHERE d.etablissement_id = $1 AND d.statut = 'a_signer'
                    AND ($2::uuid[] IS NULL OR d.id = ANY($2))
                  ORDER BY d.publie_at, d.id",
            )
            .bind(etab)
            .bind(objets)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            let lignes: Vec<(Uuid, Uuid, String, Option<NaiveDate>)> = rows
                .into_iter()
                .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3)))
                .collect();
            let eleves: Vec<Uuid> = lignes.iter().map(|l| l.1).collect();
            let dest = destinataires_decision(conn, etab, &eleves, ExigenceLien::Autorite).await?;
            let mut out = Vec::new();
            for (id, eleve, prenom, echeance) in lignes {
                let echeance_le = match echeance {
                    Some(j) => Some(fin_de_journee(conn, etab, j).await?),
                    None => None,
                };
                out.push(TacheSource {
                    objet_id: id,
                    eleve_id: Some(eleve),
                    valeurs: vec![(Var::Prenom, prenom)],
                    destinataires: dest.get(&eleve).cloned().unwrap_or_default(),
                    echeance_le,
                });
            }
            Ok(out)
        }
        "form.repondre" => {
            let lignes = formulaires_a_faire(conn, etab, objets).await?;
            let eleves: Vec<Uuid> = lignes.iter().map(|l| l.eleve).collect();
            let dest = destinataires_decision(conn, etab, &eleves, ExigenceLien::Autorite).await?;
            Ok(lignes
                .into_iter()
                .map(|l| TacheSource {
                    objet_id: l.objet,
                    eleve_id: Some(l.eleve),
                    valeurs: vec![(Var::Prenom, l.prenom)],
                    destinataires: dest.get(&l.eleve).cloned().unwrap_or_default(),
                    echeance_le: None,
                })
                .collect())
        }
        "frm.repondre" => formulaires_moteur_a_faire(conn, etab, objets).await,
        "accord.decider" => accords_a_faire(conn, etab, objets).await,
        "doc.deposer" => pieces_a_deposer(conn, etab, objets).await,
        "rdv.reserver" => {
            // Une rencontre ouverte, un enfant de la classe, aucun créneau réservé pour lui.
            let rows = sqlx::query(
                "SELECT r.id, e.id, e.prenom
                   FROM ent_rencontre r
                   JOIN ent_affectation a
                     ON a.etablissement_id = r.etablissement_id AND a.classe_id = r.classe_id
                    AND a.date_debut <= ent_aujourdhui_etab($1)
                    AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1))
                   JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
                  WHERE r.etablissement_id = $1 AND r.statut = 'ouverte'
                    AND (e.date_sortie IS NULL OR e.date_sortie > ent_aujourdhui_etab($1))
                    AND NOT EXISTS (
                        SELECT 1 FROM ent_creneau_rdv k
                         WHERE k.etablissement_id = r.etablissement_id AND k.rencontre_id = r.id
                           AND k.statut = 'reserve' AND k.eleve_id = e.id)
                  ORDER BY r.created_at, r.id, e.prenom, e.id",
            )
            .bind(etab)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            let mut lignes: Vec<(Uuid, Uuid, Uuid, String)> = Vec::new();
            for r in rows {
                let (rencontre, eleve, prenom): (Uuid, Uuid, String) =
                    (r.get(0), r.get(1), r.get(2));
                let objet = objet_paire("rdv", rencontre, eleve, 0);
                if objets.is_none_or(|o| o.contains(&objet)) {
                    lignes.push((objet, rencontre, eleve, prenom));
                }
            }
            let eleves: Vec<Uuid> = lignes.iter().map(|l| l.2).collect();
            let majeurs = majeurs_parmi(conn, etab, &eleves).await?;
            let dest =
                destinataires_decision(conn, etab, &eleves, ExigenceLien::Sollicitable).await?;
            Ok(lignes
                .into_iter()
                // L'écran propriétaire est celui du responsable : rien pour un élève majeur.
                .filter(|l| !majeurs.contains(&l.2))
                .map(|(objet, _, eleve, prenom)| TacheSource {
                    objet_id: objet,
                    eleve_id: Some(eleve),
                    valeurs: vec![(Var::Prenom, prenom)],
                    destinataires: dest.get(&eleve).cloned().unwrap_or_default(),
                    echeance_le: None,
                })
                .collect())
        }
        "pub.attente" => {
            crate::publications_an4::taches_attentes(conn, etab, objets).await
        }
        "evt.repondre" => crate::publications_an4::taches_invitations(conn, etab, objets).await,
        "insc.reinscrire" => {
            let rows = sqlx::query(
                "SELECT d.id, d.eleve_id, d.eleve_prenom
                   FROM ent_inscription_dossier d
                   JOIN ent_inscription_campagne c
                     ON c.id = d.campagne_id AND c.etablissement_id = d.etablissement_id
                  WHERE d.etablissement_id = $1 AND d.nature = 'reinscription'
                    AND c.statut = 'ouverte' AND d.eleve_id IS NOT NULL
                    -- « brouillon » : pas encore confirmée par la famille (la confirmation passe à « confirmee »).
                    AND d.statut = 'brouillon'
                    AND ($2::uuid[] IS NULL OR d.id = ANY($2))
                  ORDER BY d.eleve_prenom, d.id",
            )
            .bind(etab)
            .bind(objets)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            let lignes: Vec<(Uuid, Uuid, String)> = rows
                .into_iter()
                .map(|r| (r.get(0), r.get(1), r.get(2)))
                .collect();
            let eleves: Vec<Uuid> = lignes.iter().map(|l| l.1).collect();
            let majeurs = majeurs_parmi(conn, etab, &eleves).await?;
            let dest = destinataires_decision(conn, etab, &eleves, ExigenceLien::Autorite).await?;
            Ok(lignes
                .into_iter()
                .filter(|l| !majeurs.contains(&l.1))
                .map(|(id, eleve, prenom)| TacheSource {
                    objet_id: id,
                    eleve_id: Some(eleve),
                    valeurs: vec![(Var::Prenom, prenom)],
                    destinataires: dest.get(&eleve).cloned().unwrap_or_default(),
                    echeance_le: None,
                })
                .collect())
        }
        "dos.fiche_rentree" => {
            // Une tâche par fiche à remplir d'une campagne ouverte, pour son seul titulaire ; aucun nom, aucun enfant.
            // Titulaire actuel : une personne fusionnée depuis passe la main à celle qui porte désormais le compte.
            // Lien relu (D-342) : une personne interdite depuis l'ouverture n'est plus relancée pour une fiche qu'elle ne voit plus.
            let rows = sqlx::query(&format!(
                "SELECT f.id, p.id
                   FROM ent_fiche_rentree f
                   {}
                   JOIN ent_fiche_rentree_campagne c
                     ON c.etablissement_id = f.etablissement_id AND c.id = f.campagne_id
                  WHERE f.etablissement_id = $1 AND c.statut = 'ouverte' AND f.etat IN ('a_faire', 'en_cours')
                    AND ($2::uuid[] IS NULL OR f.id = ANY($2))
                    AND EXISTS (SELECT 1 FROM ent_fiche_rentree_enfant x
                                 WHERE x.etablissement_id = f.etablissement_id AND x.fiche_id = f.id AND {})
                  ORDER BY c.ouverte_le, f.id",
                crate::fiche_rentree::TITULAIRE_ACTUEL,
                crate::fiche_rentree::lien_ouvert_sql("p.id")
            ))
            .bind(etab)
            .bind(objets)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            Ok(rows
                .into_iter()
                .map(|r| TacheSource {
                    objet_id: r.get(0),
                    eleve_id: None,
                    valeurs: vec![],
                    destinataires: vec![Destinataire::Personne(r.get(1))],
                    echeance_le: None,
                })
                .collect())
        }
        "dos.protection_a_confirmer" => {
            // Aucune identité dans l'index : seul l'identifiant de l'objet suit (R-PO5).
            let mut out = Vec::new();
            let adresses = sqlx::query(
                "SELECT a.id FROM ent_adresse_protegee a
                  WHERE a.etablissement_id = $1 AND a.statut = 'a_traiter'
                    AND ($2::uuid[] IS NULL OR a.id = ANY($2))
                  ORDER BY a.created_at, a.id",
            )
            .bind(etab)
            .bind(objets)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            let nps = sqlx::query(
                "SELECT r.personne_id FROM ent_personne_reserve r
                  WHERE r.etablissement_id = $1 AND r.ne_pas_solliciter
                    AND r.ne_pas_solliciter_confirme_le IS NULL
                    AND ($2::uuid[] IS NULL OR r.personne_id = ANY($2))
                  ORDER BY r.ne_pas_solliciter_le, r.personne_id",
            )
            .bind(etab)
            .bind(objets)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            for r in adresses.into_iter().chain(nps) {
                out.push(TacheSource {
                    objet_id: r.get(0),
                    eleve_id: None,
                    valeurs: vec![],
                    destinataires: vec![Destinataire::File(FILE_PROTECTIONS.into())],
                    echeance_le: None,
                });
            }
            Ok(out)
        }
        "compta.bap_comptable" | "compta.bap_direction" => {
            // Socle 48 : facture rapprochée (bon à payer du comptable) ou au premier bon à payer (direction). L'index ne
            // porte ni fournisseur ni montant (R-PO5) ; les membres de la file sont calculés depuis les droits.
            let (etat, file) = if nature_code == "compta.bap_comptable" {
                ("rapprochee", FILE_COMPTA_BAP)
            } else {
                ("bon_a_payer_1", FILE_COMPTA_BAP_DIRECTION)
            };
            let rows = sqlx::query(
                "SELECT f.id, f.date_echeance FROM ent_cg_facture_fournisseur f
                  WHERE f.etablissement_id = $1 AND f.etat = $2
                    AND ($3::uuid[] IS NULL OR f.id = ANY($3))
                  ORDER BY f.date_echeance, f.id",
            )
            .bind(etab)
            .bind(etat)
            .bind(objets)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            let lignes: Vec<(Uuid, NaiveDate)> =
                rows.into_iter().map(|r| (r.get(0), r.get(1))).collect();
            let mut out = Vec::new();
            for (id, echeance) in lignes {
                out.push(TacheSource {
                    objet_id: id,
                    eleve_id: None,
                    valeurs: vec![],
                    destinataires: vec![Destinataire::File(file.into())],
                    echeance_le: Some(fin_de_journee(conn, etab, echeance).await?),
                });
            }
            Ok(out)
        }
        "fin.tache_facturation" | "fin.relances_a_valider" | "fin.brouillons_a_emettre" => {
            // Les tâches de facturation sortent de leur onglet : une par dossier à compléter (payeur manquant, prise en charge
            // à renouveler…), et une seule pour les relances ou les brouillons qui attendent une validation. Aucun montant ni
            // nom dans l'index.
            let sql = match nature_code {
                "fin.tache_facturation" => "SELECT id FROM ent_fin_tache WHERE etablissement_id = $1 AND statut = 'ouverte'
                                              AND ($2::uuid[] IS NULL OR id = ANY($2)) ORDER BY depuis, id LIMIT 500",
                "fin.relances_a_valider" => "SELECT $1::uuid WHERE EXISTS (SELECT 1 FROM ent_fin_relance
                                              WHERE etablissement_id = $1 AND statut = 'proposee')
                                              AND ($2::uuid[] IS NULL OR $1 = ANY($2))",
                _ => "SELECT $1::uuid WHERE EXISTS (SELECT 1 FROM ent_fac_facture
                        WHERE etablissement_id = $1 AND statut = 'brouillon' AND mise_de_cote_le IS NULL)
                        AND ($2::uuid[] IS NULL OR $1 = ANY($2))",
            };
            let ids: Vec<Uuid> = sqlx::query_scalar(sql).bind(etab).bind(objets).fetch_all(&mut *conn).await.map_err(db)?;
            Ok(ids
                .into_iter()
                .map(|id| TacheSource {
                    objet_id: id,
                    eleve_id: None,
                    valeurs: vec![],
                    destinataires: vec![Destinataire::File(FILE_FACTURATION.into())],
                    echeance_le: None,
                })
                .collect())
        }
        "fin.regler_rejet" => {
            // Socle 25 : rejet de prélèvement suivi d'un règlement manuel, facture encore due. Une tâche par payeur
            // (liens actifs) ; sans payeur joignable, la file de la facturation (repli).
            let rows = sqlx::query(
                "SELECT DISTINCT f.id, f.foyer_id
                   FROM ent_fin_rejet r
                   JOIN ent_fac_facture f ON f.etablissement_id = r.etablissement_id AND f.id = r.facture_id
                  WHERE r.etablissement_id = $1 AND r.suite = 'manuel'
                    AND f.statut = 'emise' AND f.type_piece = 'facture'
                    AND f.total_centimes >
                        coalesce((SELECT sum(e.montant_centimes) FROM ent_fac_encaissement e
                                   WHERE e.etablissement_id = f.etablissement_id AND e.facture_id = f.id), 0)
                      + coalesce((SELECT sum(x.montant_centimes) FROM ent_fin_lettrage x
                                   WHERE x.etablissement_id = f.etablissement_id AND x.facture_id = f.id
                                     AND x.piece = 'avoir'), 0)
                    AND ($2::uuid[] IS NULL OR f.id = ANY($2))
                  ORDER BY f.id",
            )
            .bind(etab)
            .bind(objets)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            let lignes: Vec<(Uuid, Uuid)> =
                rows.into_iter().map(|r| (r.get(0), r.get(1))).collect();
            let mut out = Vec::new();
            for (facture, foyer) in lignes {
                let comptes = crate::finances::comptes_payeurs(conn, etab, foyer).await?;
                out.push(TacheSource {
                    objet_id: facture,
                    eleve_id: None,
                    valeurs: vec![],
                    destinataires: comptes.into_iter().map(Destinataire::Compte).collect(),
                    echeance_le: None,
                });
            }
            Ok(out)
        }
        "cdi.rendre_pret" => {
            // Socle 45 : un prêt ouvert dont l'échéance est dépassée, pour l'emprunteur **qui a un compte**. Jamais de
            // file ni de liste nominative pour le personnel (R-CDI4) : sans compte, aucune tâche.
            let rows = sqlx::query(
                "SELECT p.id, p.echeance, coalesce(pe.user_id, ec.user_id)
                   FROM ent_pret p
                   JOIN ent_personne pe
                     ON pe.etablissement_id = p.etablissement_id AND pe.id = p.emprunteur_personne_id
                   LEFT JOIN ent_eleve_compte ec
                     ON ec.etablissement_id = pe.etablissement_id AND ec.eleve_id = pe.eleve_id
                  WHERE p.etablissement_id = $1 AND p.etat = 'ouvert'
                    AND p.echeance < ent_aujourdhui_etab($1)
                    AND coalesce(pe.user_id, ec.user_id) IS NOT NULL
                    AND ($2::uuid[] IS NULL OR p.id = ANY($2))
                  ORDER BY p.echeance, p.id",
            )
            .bind(etab)
            .bind(objets)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            let lignes: Vec<(Uuid, NaiveDate, Uuid)> =
                rows.into_iter().map(|r| (r.get(0), r.get(1), r.get(2))).collect();
            let mut out = Vec::new();
            for (pret, echeance, user) in lignes {
                out.push(TacheSource {
                    objet_id: pret,
                    eleve_id: None,
                    valeurs: vec![],
                    destinataires: vec![Destinataire::Compte(user)],
                    echeance_le: Some(fin_de_journee(conn, etab, echeance).await?),
                });
            }
            Ok(out)
        }
        "postbac.colle_a_noter" => {
            // Socle 51 : colle prévue dont le créneau est passé, sans note (la première note la passe à « faite »).
            let rows = sqlx::query(
                "SELECT c.id, (c.creneau_debut AT TIME ZONE 'Europe/Paris')::date, p.user_id
                   FROM ent_cpge_colle c
                   JOIN ent_agent a ON a.etablissement_id = c.etablissement_id AND a.id = c.colleur_agent_id
                   LEFT JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
                  WHERE c.etablissement_id = $1 AND c.etat = 'prevue' AND c.creneau_fin < now()
                    AND ($2::uuid[] IS NULL OR c.id = ANY($2))
                  ORDER BY c.creneau_debut, c.id",
            )
            .bind(etab)
            .bind(objets)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            Ok(rows
                .into_iter()
                .map(|r| {
                    let (id, jour, user): (Uuid, NaiveDate, Option<Uuid>) =
                        (r.get(0), r.get(1), r.get(2));
                    TacheSource {
                        objet_id: id,
                        eleve_id: None,
                        valeurs: vec![(Var::Date, jour_fr(jour))],
                        // Colleur sans compte : la coordination CPGE (repli).
                        destinataires: user.map(Destinataire::Compte).into_iter().collect(),
                        echeance_le: None,
                    }
                })
                .collect())
        }
        "rh.absence_a_valider" => {
            // Toute absence qui attend le valideur ; aucune identité ni motif ne sort (R-AP2).
            let lignes: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
                "SELECT a.id, ent_aujourdhui_etab($1, a.debut) FROM ent_absp_absence a
                  WHERE a.etablissement_id = $1 AND a.cause = 'rh'
                    AND a.etat IN ('signalee', 'declaree', 'en_instruction')
                    AND a.fin > now() - interval '30 days'
                    AND ($2::uuid[] IS NULL OR a.id = ANY($2))
                  ORDER BY a.debut, a.id LIMIT 500",
            )
            .bind(etab)
            .bind(objets)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            taches_datees(conn, etab, lignes, FILE_ABSENCES_PERSONNEL).await
        }
        "rh.cours_a_couvrir" => {
            // Absences (confirmées, non annulées) qui laissent un cours sans réponse aujourd'hui ou demain.
            let lignes: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
                "SELECT i.absence_id, min(ent_aujourdhui_etab($1, i.debut))
                   FROM ent_absp_impact i
                   JOIN ent_absp_absence a ON a.etablissement_id = i.etablissement_id AND a.id = i.absence_id
                  WHERE i.etablissement_id = $1 AND a.cause = 'rh'
                    AND a.etat NOT IN ('annulee', 'signalee')
                    AND i.type = 'seance' AND i.etat = 'a_traiter' AND i.fin > now()
                    AND ent_aujourdhui_etab($1, i.debut) <= ent_aujourdhui_etab($1) + 1
                    AND ($2::uuid[] IS NULL OR i.absence_id = ANY($2))
                  GROUP BY i.absence_id ORDER BY 2, 1",
            )
            .bind(etab)
            .bind(objets)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            taches_datees(conn, etab, lignes, FILE_REMPLACEMENTS).await
        }
        "rh.echeance_proche" => {
            // Dépassée ou à moins de 30 jours. Ni nom ni nature dans l'index.
            let lignes: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
                "SELECT e.id, e.date_echeance FROM ent_rh_echeance e
                  WHERE e.etablissement_id = $1 AND e.etat = 'ouverte'
                    AND e.date_echeance <= ent_aujourdhui_etab($1) + 30
                    AND ($2::uuid[] IS NULL OR e.id = ANY($2))
                  ORDER BY e.date_echeance, e.id LIMIT 500",
            )
            .bind(etab)
            .bind(objets)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            taches_datees(conn, etab, lignes, FILE_ECHEANCES_RH).await
        }
        "annee.jalon" => {
            let mut out = Vec::new();
            for (id, libelle, date, file, responsable) in
                crate::annee_jalons::jalons_a_rappeler(conn, etab).await?
            {
                let objet = objet_paire("jalon", id, responsable.unwrap_or_default(), 1);
                if objets.is_some_and(|o| !o.contains(&objet)) {
                    continue;
                }
                out.push(TacheSource {
                    objet_id: objet,
                    eleve_id: None,
                    valeurs: vec![(Var::Libelle, libelle)],
                    destinataires: vec![responsable.map_or_else(
                        || Destinataire::File(file.into()),
                        Destinataire::Compte,
                    )],
                    echeance_le: Some(fin_de_journee(conn, etab, date).await?),
                });
            }
            Ok(out)
        }
        "annee.dates_a_completer" => Ok(crate::annee_jalons::annees_a_dater(conn, etab, objets)
            .await?
            .into_iter()
            .map(|(annee, n)| TacheSource {
                objet_id: annee,
                eleve_id: None,
                valeurs: vec![(Var::Nombre, n.to_string())],
                destinataires: vec![Destinataire::File(FILE_ANNEE_DIRECTION.into())],
                echeance_le: None,
            })
            .collect()),
        "bat.controle_a_faire" => {
            // Contrôles actifs dans leur fenêtre de rappel, et réserves à lever sous 30 jours. La personne
            // responsable ne reçoit que si elle est encore en poste, sinon la file.
            let lignes: Vec<(Uuid, NaiveDate, Option<Uuid>)> = sqlx::query_as(
                "WITH t AS (
                    SELECT c.id, c.prochaine_le AS jour, c.responsable_user_id AS resp FROM ent_bat_controle c
                     WHERE c.etablissement_id = $1 AND c.actif
                       AND c.prochaine_le <= ent_aujourdhui_etab($1) + c.rappel_jours
                    UNION ALL
                    SELECT r.id, r.a_lever_le, c.responsable_user_id FROM ent_bat_reserve r
                      JOIN ent_bat_passage p ON p.etablissement_id = r.etablissement_id AND p.id = r.passage_id
                      JOIN ent_bat_controle c ON c.etablissement_id = p.etablissement_id AND c.id = p.controle_id
                     WHERE r.etablissement_id = $1 AND r.etat = 'ouverte' AND c.actif
                       AND r.a_lever_le <= ent_aujourdhui_etab($1) + 30)
                 SELECT t.id, t.jour,
                        (SELECT p.user_id FROM ent_agent a
                           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
                          WHERE a.etablissement_id = $1 AND p.user_id = t.resp AND a.fusionne_dans_agent_id IS NULL
                            AND ent_agent_etat(a.etablissement_id, a.id, ent_aujourdhui_etab($1)) = 'actif' LIMIT 1)
                   FROM t ORDER BY t.jour, t.id LIMIT 500",
            )
            .bind(etab)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            let mut out = Vec::new();
            for (id, jour, resp) in lignes {
                // L'objet dépend du destinataire : un changement de responsable ferme l'ancienne tâche.
                let objet = objet_paire("bat", id, resp.unwrap_or_default(), 1);
                if objets.is_some_and(|o| !o.contains(&objet)) {
                    continue;
                }
                out.push(TacheSource {
                    objet_id: objet,
                    eleve_id: None,
                    valeurs: vec![(Var::Date, jour_fr(jour))],
                    destinataires: vec![resp.map_or_else(
                        || Destinataire::File(FILE_ECHEANCES_BATIMENT.into()),
                        Destinataire::Compte,
                    )],
                    echeance_le: Some(fin_de_journee(conn, etab, jour).await?),
                });
            }
            Ok(out)
        }
        "voyages.desaccord_a_decider" => {
            // Socle 42 : un désaccord déclaré (ou une opposition d'un responsable) attend la décision motivée de la direction.
            // Une tâche par participant, pour la file de la direction (droit `voyages.autoriser`, calculé) : jamais de nom
            // d'élève ni de responsable dans l'index. Une sortie annulée, close ou refusée n'a plus rien à trancher.
            let rows = sqlx::query(
                "SELECT p.id, s.debut
                   FROM ent_sortie_exigence x
                   JOIN ent_sortie_participant p ON p.etablissement_id = x.etablissement_id AND p.id = x.participant_id
                   JOIN ent_sortie s ON s.etablissement_id = x.etablissement_id AND s.id = x.sortie_id
                  WHERE x.etablissement_id = $1 AND x.code = 'desaccord_titulaire' AND x.etat = 'attendue'
                    AND p.etat IN ('inscrit', 'pret', 'bloque')
                    AND s.etat NOT IN ('brouillon', 'close', 'refusee', 'annulee')
                    AND ($2::uuid[] IS NULL OR p.id = ANY($2))
                  ORDER BY s.debut, p.id",
            )
            .bind(etab)
            .bind(objets)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            Ok(rows
                .into_iter()
                .map(|r| TacheSource {
                    objet_id: r.get(0),
                    eleve_id: None,
                    valeurs: vec![],
                    destinataires: vec![Destinataire::File(FILE_VOYAGES_DIRECTION.into())],
                    echeance_le: Some(r.get::<DateTime<Utc>, _>(1)),
                })
                .collect())
        }
        _ => Err(EntDbError::SaisieInvalide("nature sans lecture SQL")),
    }
}

/// Tâches collectives datées : à traiter avant la fin du jour donné.
async fn taches_datees(
    conn: &mut PgConnection,
    etab: Uuid,
    lignes: Vec<(Uuid, NaiveDate)>,
    file: &str,
) -> Result<Vec<TacheSource>, EntDbError> {
    let mut out = Vec::new();
    for (id, jour) in lignes {
        out.push(TacheSource {
            objet_id: id,
            eleve_id: None,
            valeurs: vec![(Var::Date, jour_fr(jour))],
            destinataires: vec![Destinataire::File(file.into())],
            echeance_le: Some(fin_de_journee(conn, etab, jour).await?),
        });
    }
    Ok(out)
}

/// Texte d'aperçu et champs d'une carte d'action (§8.7), rendus **par le propriétaire** au moment
/// de l'ouverture (le détail n'est jamais dans l'index).
pub(crate) async fn apercu_carte(
    conn: &mut PgConnection,
    etab: Uuid,
    nature_code: &str,
    objet_id: Uuid,
) -> Result<Option<(String, Vec<ent_types::afaire::ChampAction>)>, EntDbError> {
    use ent_types::afaire::ChampAction;
    match nature_code {
        "vs.justifier_absence" => {
            let Some((_, _, prenom, debut, fin)) = absences(conn, etab, false, Some(&[objet_id]))
                .await?
                .into_iter()
                .next()
            else {
                return Ok(None);
            };
            let periode = if fin > debut {
                format!("du {} au {}", jour_fr(debut), jour_fr(fin))
            } else {
                format!("du {}", jour_fr(debut))
            };
            Ok(Some((
                format!(
                    "Vous justifiez l'absence de {prenom} {periode}. Indiquez le motif ; la vie scolaire décidera."
                ),
                vec![ChampAction {
                    code: "motif".into(),
                    libelle: "Motif de l'absence".into(),
                    obligatoire: true,
                    choix: vec![],
                }],
            )))
        }
        "form.repondre" => {
            let Some(f) = formulaires_a_faire(conn, etab, Some(&[objet_id]))
                .await?
                .into_iter()
                .next()
            else {
                return Ok(None);
            };
            Ok(Some((
                format!(
                    "« {} » concerne {}. {} Votre réponse est enregistrée au dossier de l'enfant.",
                    f.titre, f.prenom, f.texte
                ),
                vec![ChampAction {
                    code: "decision".into(),
                    libelle: "Votre réponse".into(),
                    obligatoire: true,
                    choix: vec!["accepte".into(), "refuse".into()],
                }],
            )))
        }
        "vs.signer_carnet" => {
            let Some(l) = taches_ouvertes_sql(conn, etab, nature_code, Some(&[objet_id]))
                .await?
                .into_iter()
                .next()
            else {
                return Ok(None);
            };
            let prenom = l
                .valeurs
                .iter()
                .find(|(k, _)| *k == Var::Prenom)
                .map(|v| v.1.clone());
            Ok(Some((
                format!(
                    "Vous signez le mot du carnet de {} : cela vaut prise de connaissance.",
                    prenom.unwrap_or_default()
                ),
                vec![],
            )))
        }
        "doc.signer" => {
            let r = sqlx::query(
                "SELECT d.titre, e.prenom FROM ent_doc_a_signer d
                   JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
                  WHERE d.etablissement_id = $1 AND d.id = $2 AND d.statut = 'a_signer'",
            )
            .bind(etab)
            .bind(objet_id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
            Ok(r.map(|r| {
                let (titre, prenom): (String, String) = (r.get(0), r.get(1));
                (
                    format!("Vous signez « {titre} » pour {prenom}. Cette signature vous engage."),
                    vec![],
                )
            }))
        }
        _ => Ok(None),
    }
}

/// La nature propose-t-elle une carte d'action (et non un simple lien) ?
pub fn a_carte_d_action(nature_code: &str) -> bool {
    nature(nature_code).is_some_and(|n| matches!(n.action, Some(ActionDeclaree::Carte { .. })))
}
