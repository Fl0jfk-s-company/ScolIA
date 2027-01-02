//! Socle 8, lot N2 — destinataires = **personnes** (`08_NOTIFICATIONS.md` §9.1, §15).
//!
//! Le port `destinataires` du socle 4 (A11) n'existe pas encore : cet adaptateur provisoire lit
//! `ent_eleve_lien` et `ent_personne`. Il retourne **toutes** les personnes liées à l'élève, retenues ou
//! exclues avec leur raison, au lieu de ne montrer que les comptes qui restent :
//!
//! - responsable **sans compte** (SMS, e-mail, tâche manuelle) ;
//! - exclusions tracées : fusion, lien suspendu, hors dates, interdiction de communication, « ne pas
//!   solliciter », droit du lien insuffisant, aucune coordonnée, compte non responsable ;
//! - joignabilité par canal (push, e-mail, SMS) et plancher de la nature ;
//! - dédoublonnage par destination (deux parents, un même numéro, un seul envoi, CN-33).
//!
//! Le jour d'établissement vient de `ent_aujourdhui_etab(établissement, instant)` : jamais `current_date`.
//! L'élève majeur est destinataire des natures qui le déclarent (`EleveDest`, [`eleve_lui_meme`]). Les
//! **organisations** (organisme payeur, `organisation_ref`) restent à brancher quand leur source existe.

use super::contrat::*;
use super::reglages::PrefCategorie;
use chrono::{DateTime, Utc};
use sqlx::PgConnection;
use std::collections::HashSet;
use uuid::Uuid;

/// Code d'exclusion (stocké dans `ent_ntf_destinataire.exclusion_code`).
pub mod exclusion {
    pub const PERSONNE_FUSIONNEE: &str = "personne_fusionnee";
    pub const LIEN_SUSPENDU: &str = "lien_suspendu";
    pub const LIEN_HORS_DATES: &str = "lien_hors_dates";
    pub const INTERDICTION: &str = "interdiction";
    pub const NE_PAS_SOLLICITER: &str = "ne_pas_solliciter";
    pub const DROIT_INSUFFISANT: &str = "droit_insuffisant";
    pub const COMPTE_NON_RESPONSABLE: &str = "compte_non_responsable";
    pub const AUCUNE_COORDONNEE: &str = "aucune_coordonnee";
    pub const GEL: &str = "gel";
    /// Élève sorti : les avis de la vie quotidienne sont arrêtés (`ent_diffusion_coupee`).
    pub const ELEVE_SORTI: &str = "eleve_sorti";
    /// Exclusions qui relèvent d'une **mesure de protection** : jamais détaillées à qui n'est pas habilité (R-N51).
    pub const SENSIBLES: &[&str] = &[INTERDICTION, NE_PAS_SOLLICITER, GEL];
}

/// Une personne liée à l'élève, avec tout ce qu'il faut pour la classer.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct LigneLien {
    pub personne_id: Uuid,
    pub compte_id: Option<Uuid>,
    pub foyer_id: Option<Uuid>,
    pub fusionnee: bool,
    pub suspendu: bool,
    pub hors_dates: bool,
    /// Au moins une interdiction en cours, quel que soit son objet.
    pub interdit: bool,
    /// La rubrique du droit demandé est ouverte à ce responsable, interdictions comprises (`ent_lien_rubrique_ouverte`,
    /// migration 6455) ; vrai pour un droit sans rubrique (`DroitRequis::rubrique`).
    pub rubrique_ouverte: bool,
    /// Socle 34 S0 (contre-revue M1) : la personne reçoit-elle un avis de santé (`DroitRequis::Sante`) ?
    pub sante_ok: bool,
    pub ne_pas_solliciter: bool,
    /// Le compte est membre « parent » de l'établissement (sans objet pour une personne sans compte).
    pub membre_parent: bool,
    pub email: Option<String>,
    pub telephone: Option<String>,
    pub push: bool,
}

/// Classe une ligne : `None` = retenue, sinon le code d'exclusion. Ordre = gravité de la raison.
pub fn classer(l: &LigneLien, droit: DroitRequis) -> Option<&'static str> {
    use exclusion::*;
    if l.fusionnee {
        return Some(PERSONNE_FUSIONNEE);
    }
    if l.suspendu {
        return Some(LIEN_SUSPENDU);
    }
    if l.hors_dates {
        return Some(LIEN_HORS_DATES);
    }
    if l.interdit_pour(droit) {
        return Some(INTERDICTION);
    }
    if l.ne_pas_solliciter {
        return Some(NE_PAS_SOLLICITER);
    }
    let droit_ok = match droit {
        DroitRequis::Lien => true,
        DroitRequis::Messagerie | DroitRequis::VieScolaire | DroitRequis::Notes => l.rubrique_ouverte,
        DroitRequis::Sante => l.sante_ok,
    };
    if !droit_ok {
        return Some(DROIT_INSUFFISANT);
    }
    if l.compte_id.is_some() && !l.membre_parent {
        return Some(COMPTE_NON_RESPONSABLE);
    }
    if l.compte_id.is_none() && !l.a_une_coordonnee() {
        return Some(AUCUNE_COORDONNEE);
    }
    None
}

impl LigneLien {
    /// D-342 : toute interdiction écarte, sauf pour une rubrique que la direction a rouverte à ce responsable.
    fn interdit_pour(&self, droit: DroitRequis) -> bool {
        match droit {
            DroitRequis::Messagerie | DroitRequis::VieScolaire | DroitRequis::Notes => self.interdit && !self.rubrique_ouverte,
            DroitRequis::Lien | DroitRequis::Sante => self.interdit,
        }
    }
    pub(crate) fn email_utile(&self) -> Option<String> {
        self.email.as_deref().map(|e| e.trim().to_lowercase()).filter(|e| e.contains('@'))
    }
    pub(crate) fn telephone_utile(&self) -> Option<String> {
        self.telephone.as_deref().map(ent_sms::normalize_phone).filter(|t| !t.is_empty())
    }
    pub fn a_une_coordonnee(&self) -> bool {
        self.email_utile().is_some() || self.telephone_utile().is_some()
    }
}

/// Un destinataire résolu.
#[derive(Debug, Clone)]
pub struct Resolu {
    pub ligne: LigneLien,
    /// `None` = retenu.
    pub exclusion: Option<&'static str>,
}

/// Lecture : toutes les personnes liées à l'élève, classées à l'instant `maintenant` (jour d'établissement).
pub async fn personnes_de_l_eleve(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    eleve_id: Uuid,
    droit: DroitRequis,
    maintenant: DateTime<Utc>,
) -> Result<Vec<Resolu>, sqlx::Error> {
    let lignes: Vec<LigneLien> = sqlx::query_as(
        "SELECT l.personne_id, l.user_id AS compte_id, l.foyer_id,
                (p.fusionnee_dans IS NOT NULL) AS fusionnee,
                (l.suspendu_le IS NOT NULL) AS suspendu,
                NOT ((l.date_debut IS NULL OR l.date_debut <= ent_aujourdhui_etab(l.etablissement_id, $3))
                 AND (l.date_fin IS NULL OR l.date_fin >= ent_aujourdhui_etab(l.etablissement_id, $3))) AS hors_dates,
                EXISTS (SELECT 1 FROM ent_lien_interdictions(l.etablissement_id, l.eleve_id, l.id, l.personne_id,
                                                             l.created_at, $3)) AS interdit,
                ($4::text IS NULL
                 OR ent_lien_rubrique_ouverte(l.etablissement_id, l.eleve_id, l.id, l.personne_id, l.created_at,
                                              l.autorite_parentale, $4,
                                              CASE $4 WHEN 'notes' THEN l.peut_voir_notes
                                                      WHEN 'vie_scolaire' THEN l.peut_voir_vs ELSE true END,
                                              $3)) AS rubrique_ouverte,
                -- Socle 34 S0 (contre-revue M1) : règle de santé des familles, même définition que
                -- `ent_san_famille_autorisee` (migration 6437), lue ici par personne (avec ou sans compte).
                (l.autorite_parentale
                 AND NOT ent_internat_eleve_majeur(l.etablissement_id, l.eleve_id,
                                                   ent_aujourdhui_etab(l.etablissement_id, $3))
                 AND NOT EXISTS (SELECT 1 FROM ent_lien_interdictions(l.etablissement_id, l.eleve_id, l.id, l.personne_id,
                                                                      l.created_at, $3, true))) AS sante_ok,
                EXISTS (SELECT 1 FROM ent_personne_reserve r
                         WHERE r.etablissement_id = l.etablissement_id AND r.personne_id = l.personne_id
                           AND r.ne_pas_solliciter) AS ne_pas_solliciter,
                (m.user_id IS NOT NULL) AS membre_parent,
                COALESCE(NULLIF(btrim(u.email), ''), p.email) AS email,
                COALESCE(NULLIF(btrim(u.telephone), ''), p.telephone) AS telephone,
                EXISTS (SELECT 1 FROM ent_push_device d
                         WHERE d.etablissement_id = l.etablissement_id AND d.user_id = l.user_id
                           AND ent_push_actif(d.revoked_at, d.session_id, d.last_seen_at, d.user_id, d.etablissement_id)) AS push
           FROM ent_eleve_lien l
           JOIN ent_personne p ON p.id = l.personne_id AND p.etablissement_id = l.etablissement_id
           LEFT JOIN ent_user u ON u.id = l.user_id
           LEFT JOIN ent_membership m ON m.user_id = l.user_id AND m.etablissement_id = l.etablissement_id
                                     AND m.role = 'parent'
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2
          ORDER BY l.created_at, l.id",
    )
    .bind(etablissement_id)
    .bind(eleve_id)
    .bind(maintenant)
    .bind(droit.rubrique())
    .fetch_all(&mut *conn)
    .await?;
    Ok(lignes
        .into_iter()
        .map(|ligne| {
            let exclusion = classer(&ligne, droit);
            Resolu { ligne, exclusion }
        })
        .collect())
}

/// L'élève comme destinataire de ses propres avis (`EleveDest`) : sa ligne « personne », avec son compte s'il en
/// a un. `seulement_majeur` : `None` tant qu'il est mineur (émancipé = majeur, tutelle = jamais). La personne d'un
/// élève porte son identifiant.
pub async fn eleve_lui_meme(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    eleve_id: Uuid,
    seulement_majeur: bool,
    maintenant: DateTime<Utc>,
) -> Result<Option<LigneLien>, sqlx::Error> {
    sqlx::query_as(
        "SELECT e.id AS personne_id, c.user_id AS compte_id, NULL::uuid AS foyer_id,
                false AS fusionnee, false AS suspendu, false AS hors_dates, false AS interdit,
                true AS rubrique_ouverte, true AS sante_ok,
                EXISTS (SELECT 1 FROM ent_personne_reserve r
                         WHERE r.etablissement_id = e.etablissement_id AND r.personne_id = e.id
                           AND r.ne_pas_solliciter) AS ne_pas_solliciter,
                true AS membre_parent,
                COALESCE(NULLIF(btrim(u.email), ''), p.email) AS email,
                COALESCE(NULLIF(btrim(u.telephone), ''), p.telephone) AS telephone,
                EXISTS (SELECT 1 FROM ent_push_device d
                         WHERE d.etablissement_id = e.etablissement_id AND d.user_id = c.user_id
                           AND ent_push_actif(d.revoked_at, d.session_id, d.last_seen_at, d.user_id, d.etablissement_id)) AS push
           FROM ent_eleve e
           LEFT JOIN ent_personne p ON p.etablissement_id = e.etablissement_id AND p.id = e.id
           LEFT JOIN ent_eleve_compte c ON c.etablissement_id = e.etablissement_id AND c.eleve_id = e.id
           LEFT JOIN ent_user u ON u.id = c.user_id
          WHERE e.etablissement_id = $1 AND e.id = $2
            AND (NOT $4 OR ent_internat_eleve_majeur(e.etablissement_id, e.id,
                                                     ent_aujourdhui_etab(e.etablissement_id, $3)))",
    )
    .bind(etablissement_id)
    .bind(eleve_id)
    .bind(maintenant)
    .bind(seulement_majeur)
    .fetch_optional(&mut *conn)
    .await
}

/// Un sujet est-il gelé (décès de l'élève, CN-13) ?
pub async fn sujet_gele(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    sujet_type: &str,
    sujet_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let g: Option<(i32,)> = sqlx::query_as(
        "SELECT 1 FROM ent_ntf_gel WHERE etablissement_id = $1 AND sujet_type = $2 AND sujet_id = $3
            AND leve_le IS NULL LIMIT 1",
    )
    .bind(etablissement_id)
    .bind(sujet_type)
    .bind(sujet_id)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(g.is_some())
}

/// Relecture à la remise (R-N1) : la personne est-elle encore destinataire ? `Ok(None)` = oui, sinon le code.
pub async fn reclasser(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    eleve_id: Uuid,
    personne_id: Uuid,
    droit: DroitRequis,
    maintenant: DateTime<Utc>,
) -> Result<Option<&'static str>, sqlx::Error> {
    if sujet_gele(conn, etablissement_id, "eleve", eleve_id).await? {
        return Ok(Some(exclusion::GEL));
    }
    if personne_id == eleve_id {
        return Ok(match eleve_lui_meme(conn, etablissement_id, eleve_id, true, maintenant).await? {
            Some(l) => classer(&l, droit),
            None => Some(exclusion::LIEN_SUSPENDU),
        });
    }
    let toutes = personnes_de_l_eleve(conn, etablissement_id, eleve_id, droit, maintenant).await?;
    Ok(toutes
        .into_iter()
        .find(|r| r.ligne.personne_id == personne_id)
        .map(|r| r.exclusion)
        .unwrap_or(Some(exclusion::LIEN_SUSPENDU)))
}

/// [`reclasser`] au moment d'une remise, avec l'arrêt des avis d'un élève sorti entre-temps.
pub async fn reclasser_remise(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    eleve_id: Uuid,
    personne_id: Uuid,
    nature: &NatureAvisDecl,
    maintenant: DateTime<Utc>,
) -> Result<Option<&'static str>, sqlx::Error> {
    if crate::conservation_ports_ent::diffusion_coupee(conn, etablissement_id, eleve_id, nature.code, None).await? {
        return Ok(Some(exclusion::ELEVE_SORTI));
    }
    reclasser(conn, etablissement_id, eleve_id, personne_id, nature.droit_requis, maintenant).await
}

/// Canaux externes à planifier pour une personne (§9.2) et besoin éventuel d'une tâche manuelle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanCanaux {
    pub canaux: Vec<Canal>,
    pub a_prevenir: bool,
}

/// Algorithme des canaux (R-N10) : canaux par défaut ∩ joignables ; si le plancher n'est pas satisfait, on
/// ajoute dans l'ordre push → e-mail → SMS (U2/U3 et autorisé) ; sinon tâche manuelle. U3 : tous les joignables.
/// Une personne sans compte n'a ni ENT ni push ; son SMS attend les gabarits sans compte (lot N4).
///
/// Préférences de la personne pour la catégorie (N3) : pour U0 et U1 elle retire des canaux externes ; pour U2 et
/// U3 elle ne retire rien (l'absence ne se désactive pas). Le SMS exige son consentement (`pref.sms`) sauf
/// plancher de la nature ouvert par l'établissement (`sms_u2_actif`). `None` = défauts.
pub fn planifier_canaux(n: &NatureAvisDecl, l: &LigneLien, sms_u2_actif: bool, pref: Option<PrefCategorie>) -> PlanCanaux {
    let pref = pref.unwrap_or_default();
    let retire = |c: Canal| {
        let informatif = n.urgence <= Urgence::U1;
        match c {
            Canal::Push => informatif && !pref.push,
            Canal::Email => informatif && !pref.email,
            Canal::Sms => n.urgence < Urgence::U3 && !pref.sms,
            Canal::InApp => false,
        }
    };
    let a_compte = l.compte_id.is_some();
    let push = a_compte && l.push;
    let email = l.email_utile().is_some();
    let sms = a_compte && l.telephone_utile().is_some();
    let joignable = |c: Canal| match c {
        Canal::InApp => a_compte,
        Canal::Push => push,
        Canal::Email => email,
        Canal::Sms => sms,
    };
    let mut canaux: Vec<Canal> = Vec::new();
    if a_compte {
        canaux.push(Canal::InApp);
    }
    for c in n.canaux_defaut.iter().copied().filter(|c| c.externe() && joignable(*c) && !retire(*c)) {
        canaux.push(c);
    }
    let externe = |v: &[Canal]| v.iter().any(|c| c.externe());
    if n.plancher == Plancher::Tous {
        for c in [Canal::Push, Canal::Email, Canal::Sms] {
            if joignable(c) && !canaux.contains(&c) {
                canaux.push(c);
            }
        }
    }
    if n.plancher != Plancher::InApp && !externe(&canaux) {
        for c in [Canal::Push, Canal::Email, Canal::Sms] {
            let autorise = c != Canal::Sms || (n.urgence >= Urgence::U2 && sms_u2_actif);
            if joignable(c) && autorise {
                canaux.push(c);
                break;
            }
        }
    }
    let a_prevenir = n.plancher != Plancher::InApp && !externe(&canaux);
    PlanCanaux { canaux, a_prevenir }
}

/// Destinations déjà atteintes pour un avis : une seule remise par destination et par avis (R-N22, CN-33).
#[derive(Debug, Default)]
pub struct Destinations {
    emails: HashSet<String>,
    telephones: HashSet<String>,
}

impl Destinations {
    /// `true` si la destination est nouvelle (la remise a lieu), `false` si elle est déjà servie.
    pub fn reserver(&mut self, canal: Canal, l: &LigneLien) -> bool {
        match canal {
            Canal::Email => l.email_utile().map(|e| self.emails.insert(e)).unwrap_or(true),
            Canal::Sms => l.telephone_utile().map(|t| self.telephones.insert(t)).unwrap_or(true),
            // ENT et push sont propres au compte : jamais dédoublonnés entre personnes.
            Canal::InApp | Canal::Push => true,
        }
    }
}

/// Résumé des exclusions pour un lecteur (R-N51) : le détail à qui est habilité, un nombre agrégé sinon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExclusionsVues {
    Detail(Vec<(Uuid, String)>),
    /// Exclus et non joignables fondus en un seul nombre, « moins de 3 » en dessous du seuil.
    Agrege(String),
}

pub fn exclusions_vues(exclus: &[(Uuid, String)], non_joignables: usize, habilite: bool) -> ExclusionsVues {
    if habilite {
        return ExclusionsVues::Detail(exclus.to_vec());
    }
    let n = exclus.len() + non_joignables;
    ExclusionsVues::Agrege(if n == 0 {
        "aucun".to_string()
    } else if n < 3 {
        "moins de 3".to_string()
    } else {
        n.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ntf::catalogue::{ABSENCE_CONSTATEE, RETARD_CONSTATE};

    fn ligne() -> LigneLien {
        LigneLien {
            personne_id: Uuid::nil(),
            compte_id: Some(Uuid::nil()),
            foyer_id: None,
            fusionnee: false,
            suspendu: false,
            hors_dates: false,
            interdit: false,
            rubrique_ouverte: true,
            sante_ok: true,
            ne_pas_solliciter: false,
            membre_parent: true,
            email: Some("Parent@Example.invalid".into()),
            telephone: Some("0692123456".into()),
            push: true,
        }
    }

    #[test]
    fn classement_par_gravite_et_droit_du_lien() {
        assert_eq!(classer(&ligne(), DroitRequis::VieScolaire), None);
        let mut l = ligne();
        l.rubrique_ouverte = false;
        assert_eq!(classer(&l, DroitRequis::VieScolaire), Some("droit_insuffisant"));
        assert_eq!(classer(&l, DroitRequis::Lien), None, "le lien suffit");
        assert_eq!(classer(&l, DroitRequis::Sante), None, "avis de santé : sans `peut_voir_vs`");
        // Socle 34 S0 (contre-revue M1) : sans autorité, interdit ou parent d'un majeur → pas d'avis de santé.
        let mut sans = l.clone();
        sans.sante_ok = false;
        assert_eq!(classer(&sans, DroitRequis::Sante), Some("droit_insuffisant"));
        assert_eq!(classer(&sans, DroitRequis::Lien), None);
        l.interdit = true;
        assert_eq!(classer(&l, DroitRequis::Lien), Some("interdiction"));
        l.suspendu = true;
        assert_eq!(classer(&l, DroitRequis::Lien), Some("lien_suspendu"), "suspendu passe avant");
        let mut l = ligne();
        l.ne_pas_solliciter = true;
        assert_eq!(classer(&l, DroitRequis::Lien), Some("ne_pas_solliciter"));
        let mut l = ligne();
        l.membre_parent = false;
        assert_eq!(classer(&l, DroitRequis::Lien), Some("compte_non_responsable"));
        let mut l = ligne();
        (l.compte_id, l.email, l.telephone) = (None, None, None);
        assert_eq!(classer(&l, DroitRequis::Lien), Some("aucune_coordonnee"));
        l.email = Some("sans-compte@example.invalid".into());
        assert_eq!(classer(&l, DroitRequis::Lien), None, "personne sans compte mais joignable");
    }

    #[test]
    fn canaux_avec_compte_et_sans_compte() {
        let l = ligne();
        let p = planifier_canaux(&ABSENCE_CONSTATEE, &l, false, None);
        assert_eq!(p.canaux, vec![Canal::InApp, Canal::Push]);
        assert!(!p.a_prevenir);
        // Sans appareil : le plancher « un externe » ajoute l'e-mail (le SMS exige U2 et le réglage).
        let mut sans_push = ligne();
        sans_push.push = false;
        let p = planifier_canaux(&ABSENCE_CONSTATEE, &sans_push, false, None);
        assert_eq!(p.canaux, vec![Canal::InApp, Canal::Email]);
        // Ni appareil ni e-mail : SMS si U2 et autorisé, sinon tâche manuelle.
        sans_push.email = None;
        assert!(planifier_canaux(&ABSENCE_CONSTATEE, &sans_push, false, None).a_prevenir);
        let p = planifier_canaux(&ABSENCE_CONSTATEE, &sans_push, true, None);
        assert_eq!(p.canaux, vec![Canal::InApp, Canal::Sms]);
        // Plancher « ENT » : jamais de tâche manuelle.
        let p = planifier_canaux(&RETARD_CONSTATE, &sans_push, false, None);
        assert!(!p.a_prevenir && p.canaux == vec![Canal::InApp]);
        // Sans compte : e-mail seulement, jamais d'ENT ni de push ; sans e-mail, tâche manuelle.
        let mut sans_compte = ligne();
        sans_compte.compte_id = None;
        let p = planifier_canaux(&crate::ntf::catalogue::PASSAGE_INFIRMERIE, &sans_compte, true, None);
        assert_eq!(p.canaux, vec![Canal::Email]);
        sans_compte.email = None;
        let p = planifier_canaux(&crate::ntf::catalogue::PASSAGE_INFIRMERIE, &sans_compte, true, None);
        assert!(p.canaux.is_empty() && p.a_prevenir);
    }

    #[test]
    fn preferences_retirent_pour_u0_u1_mais_pas_pour_u2() {
        let l = ligne();
        let sans_push = PrefCategorie { push: false, email: true, sms: false, resume: false };
        // U1 (retard) : la personne retire le push, l'e-mail reste.
        let p = planifier_canaux(&RETARD_CONSTATE, &l, false, Some(sans_push));
        assert_eq!(p.canaux, vec![Canal::InApp, Canal::Email]);
        // U2 (absence) : le choix ne retire pas le push, l'absence ne se désactive pas.
        let p = planifier_canaux(&ABSENCE_CONSTATEE, &l, false, Some(sans_push));
        assert_eq!(p.canaux, vec![Canal::InApp, Canal::Push]);
        // Tout retiré pour un U1 à plancher « ENT » : l'ENT seul, aucune tâche.
        let rien = PrefCategorie { push: false, email: false, sms: false, resume: false };
        let p = planifier_canaux(&RETARD_CONSTATE, &l, false, Some(rien));
        assert_eq!((p.canaux, p.a_prevenir), (vec![Canal::InApp], false));
        // Plancher « un externe » : le plancher rétablit un canal malgré le choix (avis d'infirmerie).
        let p = planifier_canaux(&crate::ntf::catalogue::PASSAGE_INFIRMERIE, &l, false, Some(rien));
        assert_eq!(p.canaux, vec![Canal::InApp, Canal::Push]);
    }

    #[test]
    fn une_seule_remise_par_destination_cn33() {
        let mut d = Destinations::default();
        let a = ligne();
        let mut b = ligne();
        b.email = Some(" parent@example.INVALID ".into());
        assert!(d.reserver(Canal::Email, &a));
        assert!(!d.reserver(Canal::Email, &b), "même adresse, casse et espaces ignorés");
        assert!(d.reserver(Canal::InApp, &b) && d.reserver(Canal::InApp, &a), "l'ENT n'est jamais dédoublonné");
        let mut c = ligne();
        c.telephone = Some("06 92 12 34 56".into());
        assert!(d.reserver(Canal::Sms, &a));
        assert!(!d.reserver(Canal::Sms, &c), "même numéro écrit autrement");
    }

    #[test]
    fn exclusions_agregees_pour_qui_n_est_pas_habilite_r_n51() {
        let e = vec![(Uuid::new_v4(), "interdiction".to_string())];
        assert!(matches!(exclusions_vues(&e, 0, true), ExclusionsVues::Detail(d) if d.len() == 1));
        assert_eq!(exclusions_vues(&e, 0, false), ExclusionsVues::Agrege("moins de 3".into()));
        assert_eq!(exclusions_vues(&[], 0, false), ExclusionsVues::Agrege("aucun".into()));
        let trois: Vec<(Uuid, String)> = (0..2).map(|_| (Uuid::new_v4(), "gel".to_string())).collect();
        assert_eq!(exclusions_vues(&trois, 1, false), ExclusionsVues::Agrege("3".into()));
    }
}
