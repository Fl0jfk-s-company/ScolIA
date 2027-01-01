//! Réglages fins des notifications (audit EQ010 et EQ037).
//!
//! - quatre **lignes** par personne (absences et retards, notes et travail, argent et documents, vie de
//!   l'établissement) qui remplacent au besoin le réglage général, avec toujours au moins un canal ;
//! - des heures calmes de **fin de semaine** différentes ;
//! - les alertes de sécurité, de santé et de permanence ne sont **jamais** retenues ni regroupées.

use crate::notifications::{dans_plage, db, echeance_locale, preferences_de, Preferences};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, Duration, NaiveDateTime, NaiveTime, Timelike, Utc, Weekday};
use ent_types::communication::{LigneNotifDto, ReglagesFinsDto};
use sqlx::PgConnection;
use uuid::Uuid;

/// Les quatre lignes, dans l'ordre d'affichage.
pub const LIGNES: [&str; 4] = ["absences", "travail", "argent", "vie"];

/// Alertes qui partent tout de suite, quelles que soient les heures calmes et le résumé.
pub fn alerte_urgente(kind: &str) -> bool {
    kind.starts_with("sante.")
        || matches!(
            kind,
            "infirmerie_passage"
                | "internat_alerte"
                | "internat_cas_ouvert"
                | "internat_retour_demande"
                | "internat_etude_non_pointee"
                | "acces.alerte"
                | "absent_puis_present"
                | "ressources.alerte_securite"
        )
}

/// Avis que les heures calmes de l'ÉTABLISSEMENT ne retardent jamais : les alertes urgentes, et ce qui n'a de sens que tout de
/// suite (élève absent, danger grave, appel en cours, visiteur à l'accueil). Les heures calmes choisies par la personne restent.
pub fn jamais_retardee(kind: &str) -> bool {
    alerte_urgente(kind)
        || matches!(
            kind,
            "absence_constatee"
                | "accueil_sortie"
                | "absence_personnel.remplacement"
                | "accueil.alerte"
                | "accueil.danger"
                | "accueil.ppms_familles"
                | "agenda.visiteur_arrive"
                | "assiduite.alerte_urgente"
                | "discipline.appel_vie_scolaire"
                | "ecole_appel_retard"
                | "edt.changement_non_accuse"
                | "securite.alerte_acces"
                | "sorties.parti_sans_autorisation"
                | "sorties.retour_manquant"
                | "suivi.alerte_dossier"
                | "visio_rappel_rdv"
                | "accueil_visiteur"
                | "acces.secours"
                | "acces.visite"
                | "discipline.incident_grave"
                | "internat_absence_nuit"
                | "internat_absence_nuit_annulee"
                | "internat_malaise"
                | "periscolaire_non_recuperes"
                | "voyages_avis_familles"
                | "voyages_terrain"
                | "rgpd.violation_declaree"
                | "rgpd.violation_echeance_72h"
                | "restauration_assiettes_adaptees"
                | "securite_locaux.dgi"
                | "suivi.urgent"
                | "support.urgence"
                | "transport_non_monte"
                | "visio_appel_entrant"
        )
}

/// Avis qu'aucune préférence ne supprime : la personne choisit les autres canaux et l'heure, jamais de le perdre.
/// Départ de son enfant annoncé à l'autre titulaire de l'autorité parentale. Le filtre d'interdiction de
/// communication, lui, s'applique toujours (il est appliqué au choix des destinataires).
pub fn avis_obligatoire(kind: &str) -> bool {
    kind == "inscriptions.depart"
}

/// Ligne de réglage d'une nature ; `None` : seul le réglage général s'applique.
pub fn ligne_de(kind: &str) -> Option<&'static str> {
    if alerte_urgente(kind) {
        return None;
    }
    let commence = |p: &[&str]| p.iter().any(|p| kind.starts_with(p));
    Some(if commence(&["absence_", "retard", "present_malgre"]) {
        "absences"
    } else if commence(&[
        "copie_",
        "travail_",
        "examens.",
        "postbac.",
        "periode",
        "trimestre",
        "semestre",
    ]) {
        "travail"
    } else if commence(&[
        "regie",
        "compta.",
        "bourse_",
        "formulaire",
        "rgpd.extrait",
        "facture",
        "quittance",
        "fin.",
        "paiements.",
        "inscriptions.",
        "documents.",
    ]) {
        "argent"
    } else if commence(&[
        "annonce",
        "campagne",
        "agenda_",
        "reunion_",
        "rdv_",
        "rencontre",
        "rendezvous_",
        "voyages_",
        "messagerie",
    ]) {
        "vie"
    } else {
        return None;
    })
}

/// Catégories du moteur récent couvertes par une ligne.
fn categories(ligne: &str) -> &'static [&'static str] {
    match ligne {
        "absences" => &["vie_scolaire"],
        "travail" => &["evaluations"],
        "argent" => &["finances", "documents", "inscriptions"],
        _ => &["messagerie", "agenda"],
    }
}

/// Plage de fin de semaine, en minutes depuis minuit.
pub(crate) type PlageWe = Option<(u16, u16)>;

pub(crate) async fn plage_we(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<PlageWe, EntDbError> {
    let l: Option<(Option<i16>, Option<i16>)> = sqlx::query_as(
        "SELECT calme_we_debut, calme_we_fin FROM ent_preference_notification
          WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(user)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(match l {
        Some((Some(d), Some(f))) => Some((d as u16, f as u16)),
        _ => None,
    })
}

/// Réglage effectif pour une nature : ligne personnalisée, ou rien du tout pour une alerte urgente.
pub(crate) async fn pour_nature(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    kind: &str,
) -> Result<(Preferences, PlageWe), EntDbError> {
    let mut pref = preferences_de(conn, etab, user).await?;
    if alerte_urgente(kind) {
        pref.calme_debut = None;
        pref.calme_fin = None;
        pref.resume = "immediat".into();
        return Ok((pref, None));
    }
    if let Some(ligne) = ligne_de(kind) {
        let l: Option<(bool, bool, bool, String)> = sqlx::query_as(
            "SELECT canal_email, canal_sms, canal_push, resume FROM ent_preference_notification_ligne
              WHERE etablissement_id = $1 AND user_id = $2 AND ligne = $3",
        )
        .bind(etab)
        .bind(user)
        .bind(ligne)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        if let Some((email, sms, push, resume)) = l {
            (pref.email, pref.sms, pref.push, pref.resume) = (email, sms, push, resume);
        }
    }
    if avis_obligatoire(kind) {
        pref.email = true;
    }
    let we = plage_we(conn, etab, user).await?;
    Ok((pref, we))
}

/// Ce que les réglages de la personne disent d'un envoi à l'instant donné (N11 : les envois directs les suivent aussi).
pub(crate) enum Consigne {
    /// Canal coupé par la personne pour ce sujet.
    Coupe,
    /// Canal voulu, rien ne retarde l'envoi.
    Maintenant,
    /// Canal voulu, mais heures calmes (ou résumé) : à planifier, pas à envoyer tout de suite.
    PlusTard,
}

pub(crate) async fn consigne(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    kind: &str,
    canal: &str,
    maintenant: DateTime<Utc>,
) -> Result<Consigne, EntDbError> {
    let (pref, we) = pour_nature(conn, etab, user, kind).await?;
    let voulu = match canal {
        "email" => pref.email,
        "sms" => pref.sms,
        "push" => pref.push,
        _ => false,
    };
    if !voulu {
        return Ok(Consigne::Coupe);
    }
    let local: NaiveDateTime = sqlx::query_scalar(
        "SELECT $2::timestamptz AT TIME ZONE COALESCE(
                    (SELECT p.fuseau FROM ent_etablissement_parametre p WHERE p.etablissement_id = $1),
                    'Europe/Paris')",
    )
    .bind(etab)
    .bind(maintenant)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if echeance_avec_we(&pref, we, canal, false, local) == local {
        Ok(Consigne::Maintenant)
    } else {
        Ok(Consigne::PlusTard)
    }
}

/// Compte membre de l'établissement qui porte cette adresse ; `None` : personne sans compte, donc sans réglage.
pub(crate) async fn compte_de_l_adresse(
    conn: &mut PgConnection,
    etab: Uuid,
    adresse: &str,
) -> Result<Option<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT u.id FROM ent_user u
           JOIN ent_membership m ON m.user_id = u.id AND m.etablissement_id = $1
          WHERE lower(u.email) = lower(btrim($2))
          LIMIT 1",
    )
    .bind(etab)
    .bind(adresse)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)
}

/// Échéance locale avec des heures calmes distinctes le samedi et le dimanche.
pub fn echeance_avec_we(
    pref: &Preferences,
    we: PlageWe,
    canal: &str,
    regroupable: bool,
    local: NaiveDateTime,
) -> NaiveDateTime {
    let Some(we) = we else {
        return echeance_locale(pref, canal, regroupable, local);
    };
    let sans_calme = Preferences {
        calme_debut: None,
        calme_fin: None,
        ..pref.clone()
    };
    let mut t = echeance_locale(&sans_calme, canal, regroupable, local);
    // La fin d'une plage peut tomber dans la plage du jour suivant : on avance jusqu'à en être sorti.
    for _ in 0..4 {
        let plage = if matches!(t.weekday(), Weekday::Sat | Weekday::Sun) {
            Some(we)
        } else {
            pref.calme_debut.zip(pref.calme_fin)
        };
        let Some((d, f)) = plage else { break };
        if !dans_plage((t.hour() * 60 + t.minute()) as u16, d, f) {
            break;
        }
        let Some(heure) = NaiveTime::from_hms_opt(u32::from(f / 60), u32::from(f % 60), 0) else {
            break;
        };
        let mut fin = t.date().and_time(heure);
        if fin <= t {
            fin += Duration::days(1);
        }
        t = fin;
    }
    t
}

/// Premier instant ≥ `t` hors des heures calmes de l'établissement ET de celles de la personne : sortir des unes peut faire
/// entrer dans les autres (calme commun jusqu'à 7 h, calme personnel jusqu'à 9 h). Si les deux ne laissent aucune heure
/// libre, le choix de la personne l'emporte : l'envoi part à l'heure `t`, déjà hors de ses heures calmes.
pub fn hors_des_deux_calmes(
    pref: &Preferences,
    we: PlageWe,
    canal: &str,
    depart: NaiveDateTime,
    etablissement: crate::ntf::temps::Calme,
) -> NaiveDateTime {
    let mut t = depart;
    for _ in 0..16 {
        let commun = crate::ntf::temps::sortir_du_calme(t, etablissement);
        let suivant = echeance_avec_we(pref, we, canal, false, commun);
        if suivant == t {
            return t;
        }
        t = suivant;
    }
    depart
}

impl PgEnt {
    /// Fin de semaine et lignes de la personne connectée.
    pub async fn mes_reglages_fins_notification(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<ReglagesFinsDto, EntDbError> {
        let mut c = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let general = preferences_de(&mut c, etab, user).await?;
        let we = plage_we(&mut c, etab, user).await?;
        let choisies: Vec<(String, bool, bool, bool, String)> = sqlx::query_as(
            "SELECT ligne, canal_email, canal_sms, canal_push, resume FROM ent_preference_notification_ligne
              WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(user)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let lignes = LIGNES
            .iter()
            .map(|code| match choisies.iter().find(|l| l.0 == *code) {
                Some((_, email, sms, push, resume)) => LigneNotifDto {
                    ligne: code.to_string(),
                    personnalise: true,
                    email: *email,
                    sms: *sms,
                    push: *push,
                    quotidien: resume == "quotidien",
                },
                None => LigneNotifDto {
                    ligne: code.to_string(),
                    personnalise: false,
                    email: general.email,
                    sms: general.sms,
                    push: general.push,
                    quotidien: general.resume == "quotidien",
                },
            })
            .collect();
        Ok(ReglagesFinsDto {
            calme_we_debut: we.map(|p| p.0),
            calme_we_fin: we.map(|p| p.1),
            lignes,
        })
    }

    /// Remplace les réglages fins de la personne connectée. Une ligne non personnalisée suit le réglage général.
    pub async fn definir_reglages_fins_notification(
        &self,
        etab: Uuid,
        user: Uuid,
        r: ReglagesFinsDto,
    ) -> Result<ReglagesFinsDto, EntDbError> {
        match (r.calme_we_debut, r.calme_we_fin) {
            (None, None) => {}
            (Some(d), Some(f)) if d < 1440 && f < 1440 && d != f => {}
            _ => return Err(EntDbError::SaisieInvalide("heures calmes invalides")),
        }
        for l in &r.lignes {
            if !LIGNES.contains(&l.ligne.as_str()) {
                return Err(EntDbError::SaisieInvalide("ligne de notification inconnue"));
            }
            if l.personnalise && !(l.email || l.sms || l.push) {
                return Err(EntDbError::SaisieInvalide(
                    "gardez au moins un canal sur chaque ligne",
                ));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let membre: Option<(i32,)> = sqlx::query_as(
            "SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(user)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if membre.is_none() {
            return Err(EntDbError::Forbidden);
        }
        let general = preferences_de(&mut tx, etab, user).await?;
        sqlx::query(
            "INSERT INTO ent_preference_notification (etablissement_id, user_id, calme_we_debut, calme_we_fin)
             VALUES ($1,$2,$3,$4)
             ON CONFLICT (etablissement_id, user_id) DO UPDATE SET
                calme_we_debut = EXCLUDED.calme_we_debut, calme_we_fin = EXCLUDED.calme_we_fin, updated_at = now()",
        )
        .bind(etab)
        .bind(user)
        .bind(r.calme_we_debut.map(|v| v as i16))
        .bind(r.calme_we_fin.map(|v| v as i16))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Moteur récent : la préférence est portée par la personne, catégorie par catégorie.
        let personne: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2 AND fusionnee_dans IS NULL",
        )
        .bind(etab)
        .bind(user)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        for l in &r.lignes {
            let resume = if l.quotidien { "quotidien" } else { "immediat" };
            if l.personnalise {
                sqlx::query(
                    "INSERT INTO ent_preference_notification_ligne
                        (etablissement_id, user_id, ligne, canal_email, canal_sms, canal_push, resume)
                     VALUES ($1,$2,$3,$4,$5,$6,$7)
                     ON CONFLICT (etablissement_id, user_id, ligne) DO UPDATE SET
                        canal_email = EXCLUDED.canal_email, canal_sms = EXCLUDED.canal_sms,
                        canal_push = EXCLUDED.canal_push, resume = EXCLUDED.resume, maj_le = now()",
                )
                .bind(etab)
                .bind(user)
                .bind(&l.ligne)
                .bind(l.email)
                .bind(l.sms)
                .bind(l.push)
                .bind(resume)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            } else {
                let supprimee = sqlx::query(
                    "DELETE FROM ent_preference_notification_ligne
                      WHERE etablissement_id = $1 AND user_id = $2 AND ligne = $3",
                )
                .bind(etab)
                .bind(user)
                .bind(&l.ligne)
                .execute(&mut *tx)
                .await
                .map_err(db)?
                .rows_affected();
                if supprimee == 0 {
                    continue;
                }
            }
            let Some(personne) = personne else { continue };
            let (push, email, sms, quotidien) = if l.personnalise {
                (l.push, l.email, l.sms, l.quotidien)
            } else {
                (
                    general.push,
                    general.email,
                    general.sms,
                    general.resume == "quotidien",
                )
            };
            for categorie in categories(&l.ligne) {
                sqlx::query(
                    "INSERT INTO ent_ntf_preference (etablissement_id, personne_id, categorie, push, email, sms, resume, maj_le)
                     VALUES ($1,$2,$3,$4,$5,$6,$7,$8)
                     ON CONFLICT (etablissement_id, personne_id, categorie) DO UPDATE SET
                        push = EXCLUDED.push, email = EXCLUDED.email, sms = EXCLUDED.sms,
                        resume = EXCLUDED.resume, maj_le = EXCLUDED.maj_le",
                )
                .bind(etab)
                .bind(personne)
                .bind(*categorie)
                .bind(push)
                .bind(email)
                .bind(sms)
                .bind(quotidien)
                .bind(Utc::now())
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        tx.commit().await.map_err(db)?;
        self.mes_reglages_fins_notification(etab, user).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn les_alertes_n_ont_pas_de_ligne_et_les_natures_courantes_en_ont_une() {
        for k in [
            "infirmerie_passage",
            "internat_cas_ouvert",
            "sante.rappeler_infirmerie",
            "acces.alerte",
        ] {
            assert!(alerte_urgente(k) && ligne_de(k).is_none(), "{k}");
        }
        assert_eq!(ligne_de("absence_constatee"), Some("absences"));
        assert_eq!(ligne_de("copie_corrigee"), Some("travail"));
        assert_eq!(ligne_de("formulaire"), Some("argent"));
        assert_eq!(ligne_de("campagne"), Some("vie"));
    }

    #[test]
    fn la_fin_de_semaine_a_ses_propres_heures() {
        let pref = Preferences {
            calme_debut: Some(21 * 60),
            calme_fin: Some(7 * 60),
            ..Preferences::default()
        };
        let le = |j: u32, h: u32| {
            NaiveDate::from_ymd_opt(2026, 12, j)
                .unwrap()
                .and_hms_opt(h, 0, 0)
                .unwrap()
        };
        // Samedi 19 décembre 2026 à 8 h : la plage de semaine est finie, celle de fin de semaine court jusqu'à 10 h.
        let we = Some((22 * 60, 10 * 60));
        assert_eq!(
            echeance_avec_we(&pref, we, "push", false, le(19, 8)),
            le(19, 10)
        );
        assert_eq!(
            echeance_avec_we(&pref, None, "push", false, le(19, 8)),
            le(19, 8)
        );
        // Vendredi 18 à 23 h : la plage de semaine finit samedi à 7 h, encore calme jusqu'à 10 h.
        assert_eq!(
            echeance_avec_we(&pref, we, "push", false, le(18, 23)),
            le(19, 10)
        );
    }

    #[test]
    fn le_calme_de_l_etablissement_ne_fait_pas_entrer_dans_celui_de_la_personne() {
        use crate::ntf::temps::{Calme, Plage};
        let le = |j: u32, h: u32| {
            NaiveDate::from_ymd_opt(2026, 12, j)
                .unwrap()
                .and_hms_opt(h, 0, 0)
                .unwrap()
        };
        let commun = |debut: u16, fin: u16| Calme {
            plage: Some(Plage { debut: debut * 60, fin: fin * 60 }),
            jours: 1 << 6,
        };
        let pref = Preferences {
            calme_debut: Some(21 * 60),
            calme_fin: Some(9 * 60),
            ..Preferences::default()
        };
        // Dimanche 20 décembre à 15 h : calme commun jusqu'à lundi 7 h, calme personnel jusqu'à 9 h.
        assert_eq!(hors_des_deux_calmes(&pref, None, "push", le(20, 15), commun(20, 7)), le(21, 9));
        // Hors des deux : rien ne bouge.
        assert_eq!(hors_des_deux_calmes(&pref, None, "push", le(21, 12), commun(20, 7)), le(21, 12));
        // Aucune heure libre à elles deux : pas de report sans fin.
        assert_eq!(hors_des_deux_calmes(&pref, None, "push", le(21, 12), commun(9, 21)), le(21, 12));
    }

    #[test]
    fn ce_qui_ne_peut_pas_attendre_n_est_pas_retarde_par_l_etablissement() {
        for k in [
            "absence_constatee",
            "securite_locaux.dgi",
            "suivi.urgent",
            "visio_appel_entrant",
            "acces.alerte",
            "internat_absence_nuit",
            "internat_absence_nuit_annulee",
            "internat_malaise",
            "periscolaire_non_recuperes",
            "voyages_avis_familles",
            "voyages_terrain",
            "transport_non_monte",
            "restauration_assiettes_adaptees",
            "sante.urgence_classe",
            "absence_personnel.remplacement",
            "accueil.alerte",
            "accueil.danger",
            "accueil.ppms_familles",
            "agenda.visiteur_arrive",
            "assiduite.alerte_urgente",
            "discipline.appel_vie_scolaire",
            "ecole_appel_retard",
            "edt.changement_non_accuse",
            "securite.alerte_acces",
            "sorties.parti_sans_autorisation",
            "sorties.retour_manquant",
            "suivi.alerte_dossier",
            "visio_rappel_rdv",
        ] {
            assert!(jamais_retardee(k), "{k}");
        }
        for k in ["absence_justifiee", "copie_corrigee", "campagne", "formulaire"] {
            assert!(!jamais_retardee(k), "{k}");
        }
    }

    /// Une nature dont le nom annonce une urgence est soit jamais retardée, soit écartée ici avec sa raison.
    #[test]
    fn aucune_nature_urgente_n_est_oubliee() {
        // Bilan de seuils de vigilance, lu à tête reposée.
        const PEUVENT_ATTENDRE: &[&str] = &["discipline.vigilance_alerte"];
        let mut dossiers = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        let mut oubliees = std::collections::BTreeSet::new();
        while let Some(d) = dossiers.pop() {
            for e in std::fs::read_dir(d).unwrap() {
                let chemin = e.unwrap().path();
                let nom = chemin.file_name().unwrap().to_string_lossy().into_owned();
                if chemin.is_dir() {
                    dossiers.push(chemin);
                    continue;
                }
                if !nom.ends_with(".rs") || nom.starts_with("tests") {
                    continue;
                }
                let source = std::fs::read_to_string(&chemin).unwrap();
                for ligne in source.lines().filter(|l| l.contains("kind") || l.contains("KIND")) {
                    // Les textes entre guillemets sont les morceaux de rang impair.
                    for texte in ligne.split('"').skip(1).step_by(2) {
                        let nature = texte.split([':', '{']).next().unwrap_or("");
                        let annonce = ["alerte", "urgence", "urgent", "grave", "manquant"].iter().any(|m| nature.contains(m));
                        let forme = nature.contains(['.', '_'])
                            && nature.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_');
                        if annonce && forme && !jamais_retardee(nature) && !PEUVENT_ATTENDRE.contains(&nature) {
                            oubliees.insert(format!("{nature} ({nom})"));
                        }
                    }
                }
            }
        }
        assert!(oubliees.is_empty(), "à ajouter à jamais_retardee ou à motiver : {oubliees:?}");
    }
}
