//! Socle 21, lot V16 « enseignements externes et contrôle du baccalauréat » (EVA-240 à 242, EVA-280, R-V38, R-V45,
//! R-29, CE-67, CE-68, CE-91). Complète V5, qui déclare les enseignements suivis hors de l'établissement et saisit leurs
//! moyennes (migration 466, 477, 478).
//!
//! * **Moyennes externes attendues** : pour une classe et une période, chaque enseignement suivi ailleurs par un élève
//!   de la classe, l'état de sa moyenne et la dernière relance de l'organisme. Une moyenne manquante devient « à
//!   relancer » à J-15 de l'arrêt de la classe (EVA-242), « en retard » une fois l'arrêt passé.
//! * **Relance** : ScolIA ne contacte jamais l'organisme (D-013, CE-68 : rien ne passe automatiquement entre deux
//!   établissements). Le message est **préparé** (état civil, document pour un tiers, R-V36), relu et envoyé par la
//!   personne, puis la relance est **tracée** (ajout seul, une par enseignement, période et jour).
//! * **Évolutions d'un enseignement externe** (clôture, libellé, référent) : la garde de 477 les permet ; elles sont
//!   désormais journalisées avec l'auteur et un motif (ajout seul).
//! * **Contrôle du baccalauréat** (EVA-280) : lecture seule ; il liste, sur la dernière période d'une classe de 1ʳᵉ ou
//!   de terminale, les élèves et enseignements sans moyenne annuelle chiffrée, hors dispense, et l'évaluation de
//!   remplacement déjà convoquée (V4, R-29).
//!
//! **Droits** (D-069, valeurs prudentes, aucune nouvelle `Action`) : moyennes attendues, relances et journal relèvent
//! de la direction (`notes.corriger`) et du secrétariat (`livrets.exporter`, portée établissement) ; seule la direction
//! lit le statut exact d'une moyenne (une dispense n'est jamais servie hors direction) et fait évoluer un enseignement
//! externe (elle l'a déclaré, V5). Le contrôle du baccalauréat est ouvert à `periodes.verrouiller`, à `notes.corriger`
//! et au professeur principal de la classe. Un élève protégé reste caché à qui n'a pas à le voir. Famille et élève :
//! refusés partout.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::evaluations_v16::{
    ControleBacDto, JournalEnseignementExterneDto, ManqueBacDto, ModifierEnseignementExterneBody,
    MoyenneAttendueDto, MoyennesAttenduesDto, RelanceExterneDto, RelancePrepareeDto,
    TracerRelanceBody, CANAUX_RELANCE, JOURS_AVANT_ARRET_RELANCE,
};
use sqlx::postgres::PgRow;
use sqlx::Row;
use uuid::Uuid;

use crate::evaluations::{conflit, db, introuvable, refus, texte_borne};
use crate::evaluations_v1::moyennes_tx;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Délai entre deux relances d'une moyenne en retard (après l'arrêt) avant qu'elle redevienne « à relancer ».
const JOURS_ENTRE_RELANCES_EN_RETARD: i64 = 7;

/// Une classe pour une période : dates, échéance, état.
pub(crate) struct ClassePeriode {
    periode_id: Uuid,
    classe_id: Uuid,
    annee_id: Uuid,
    debut: NaiveDate,
    fin: NaiveDate,
    libelle_periode: String,
    libelle_classe: String,
    date_arret: Option<NaiveDate>,
    etat: String,
}

/// Niveau du baccalauréat lu sur le code et le libellé du niveau de la classe. La voie professionnelle (CCF) et le CAP
/// sont exclus : la règle du contrôle continu (R-29) vise le baccalauréat général et technologique.
pub(crate) fn niveau_bac(code: &str, libelle: &str) -> Option<&'static str> {
    let c = code.trim().to_lowercase();
    let l = libelle.trim().to_lowercase();
    // Libellé : « pro », « professionnel(le) » ou « CAP » comme mots entiers ; une sous-chaîne (« approfondissement »,
    // « projet », « capacitaire ») ne fait pas sortir la classe du contrôle.
    let mot_exclu = |w: &str| w == "pro" || w.starts_with("profession") || w == "cap";
    if c.contains("pro")
        || c.contains("cap")
        || l.split(|x: char| !x.is_alphanumeric()).any(mot_exclu)
    {
        return None;
    }
    let premiere_code = matches!(
        c.as_str(),
        "1" | "1re" | "1ere" | "1ère" | "1e" | "1g" | "1t" | "1gt"
    );
    let terminale_code = matches!(
        c.as_str(),
        "t" | "tle" | "term" | "tg" | "tt" | "tgt" | "terminale"
    );
    // Libellé : « 1re », « 1ère », « Première », « Terminale », suivi d'une fin de mot.
    let debut_mot = |prefixe: &str| {
        l.strip_prefix(prefixe)
            .is_some_and(|reste| reste.chars().next().is_none_or(|x| !x.is_alphanumeric()))
    };
    let premiere_lib = [
        "1re",
        "1 re",
        "1ère",
        "1 ère",
        "1ere",
        "première",
        "premiere",
    ]
    .iter()
    .any(|p| debut_mot(p));
    let terminale_lib = ["terminale", "tle"].iter().any(|p| debut_mot(p));
    if premiere_code || premiere_lib {
        Some("premiere")
    } else if terminale_code || terminale_lib {
        Some("terminale")
    } else {
        None
    }
}

/// Une moyenne attendue est-elle à relancer ? (EVA-242)
///
/// Rien n'est saisi (ou « en attente »), la date d'arrêt est connue et on est dans la fenêtre J-15 : à relancer si
/// aucune relance n'a été tracée depuis l'ouverture de la fenêtre ; une fois l'arrêt passé (ou la classe arrêtée),
/// la moyenne est « en retard » et redevient à relancer tous les sept jours.
pub(crate) fn a_relancer(
    saisie: bool,
    classe_ouverte: bool,
    date_arret: Option<NaiveDate>,
    jour: NaiveDate,
    derniere_relance: Option<NaiveDate>,
) -> (bool, bool) {
    if saisie {
        return (false, false);
    }
    let Some(arret) = date_arret else {
        return (false, !classe_ouverte);
    };
    let en_retard = !classe_ouverte || jour > arret;
    let ouverture = arret - chrono::Duration::days(JOURS_AVANT_ARRET_RELANCE);
    if jour < ouverture {
        return (false, en_retard);
    }
    let relancer = if en_retard {
        derniere_relance.is_none_or(|r| {
            r < ouverture || (jour - r).num_days() >= JOURS_ENTRE_RELANCES_EN_RETARD
        })
    } else {
        derniere_relance.is_none_or(|r| r < ouverture)
    };
    (relancer, en_retard)
}

fn organisme_en_clair(organisme: &str, libelle: Option<&str>) -> String {
    if let Some(l) = libelle.filter(|l| !l.trim().is_empty()) {
        return format!("auprès de « {} »", l.trim());
    }
    match organisme {
        "cned" => "auprès du CNED",
        "etablissement" => "dans l'établissement partenaire",
        "conservatoire" => "au conservatoire",
        "etranger" => "dans l'établissement d'accueil à l'étranger",
        _ => "auprès de l'organisme qui l'évalue",
    }
    .to_string()
}

/// Message de relance préparé (à relire) : état civil de l'élève (document pour un tiers, R-V36), aucune note ni
/// donnée de l'établissement autre que la classe et la date d'arrêt.
#[allow(clippy::too_many_arguments)]
pub(crate) fn message_relance(
    prenom: &str,
    nom: &str,
    classe: &str,
    matiere: &str,
    organisme: &str,
    referent: Option<&str>,
    periode: &str,
    echeance: NaiveDate,
) -> (String, String) {
    // « Moyenne en » : pas d'élision à faire devant une voyelle (« Moyenne de Allemand »).
    let objet = format!("Moyenne en {matiere} de {prenom} {nom} : {periode}");
    let salutation = match referent.filter(|r| !r.trim().is_empty()) {
        Some(r) => format!("Bonjour {},", r.trim()),
        None => "Bonjour,".to_string(),
    };
    let message = format!(
        "{salutation}\n\n{prenom} {nom}, élève de la classe {classe}, suit l'enseignement « {matiere} » {organisme}. Les notes de la période « {periode} » seront arrêtées le {date}.\n\nPourriez-vous nous transmettre, \
         avant cette date, sa moyenne pour cette période (en précisant le barème) et, si possible, votre appréciation, \
         accompagnées du relevé ?\n\nMerci par avance.\nLe secrétariat de l'établissement",
        date = echeance.format("%d/%m/%Y"),
    );
    (objet, message)
}

pub(crate) async fn classe_periode_tx(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    periode: Uuid,
    classe: Uuid,
) -> Result<ClassePeriode, EntDbError> {
    let l = sqlx::query(
        "SELECT p.annee_id, p.date_debut, p.date_fin, p.libelle AS libelle_periode, c.libelle AS libelle_classe,
                COALESCE(e.date_arret_effective, p.date_arret_notes) AS date_arret, COALESCE(e.etat, 'ouverte') AS etat,
                (ent_periodisation_pour_classe(c.etablissement_id, c.id) = p.periodisation_id) AS applicable
           FROM public.ent_periode p
           JOIN public.ent_classe c ON c.id = $3 AND c.etablissement_id = p.etablissement_id AND c.annee_id = p.annee_id
           LEFT JOIN public.eva_periode_etat e
             ON e.etablissement_id = p.etablissement_id AND e.periode_id = p.id AND e.classe_id = c.id
          WHERE p.etablissement_id = $1 AND p.id = $2",
    )
    .bind(etab)
    .bind(periode)
    .bind(classe)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    if !l
        .try_get::<Option<bool>, _>("applicable")
        .map_err(db)?
        .unwrap_or(false)
    {
        return Err(refus(
            "cette période n'appartient pas à la périodisation de la classe",
        ));
    }
    Ok(ClassePeriode {
        periode_id: periode,
        classe_id: classe,
        annee_id: l.try_get("annee_id").map_err(db)?,
        debut: l.try_get("date_debut").map_err(db)?,
        fin: l.try_get("date_fin").map_err(db)?,
        libelle_periode: l.try_get("libelle_periode").map_err(db)?,
        libelle_classe: l.try_get("libelle_classe").map_err(db)?,
        date_arret: l.try_get("date_arret").map_err(db)?,
        etat: l.try_get("etat").map_err(db)?,
    })
}

async fn eleves_classe_tx(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    cp: &ClassePeriode,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT eleve_id FROM eva_v16_eleves_classe_periode($1, $2, $3) ORDER BY eleve_id",
    )
    .bind(etab)
    .bind(cp.periode_id)
    .bind(cp.classe_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)
}

/// Classe de rattachement d'un élève pour une période : sa dernière affectation de classe qui recoupe la période.
async fn classe_de_l_eleve_tx(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    eleve: Uuid,
    periode: Uuid,
) -> Result<Option<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT a.classe_id FROM public.ent_affectation a
           JOIN public.ent_periode p ON p.id = $3 AND p.etablissement_id = a.etablissement_id
          WHERE a.etablissement_id = $1 AND a.eleve_id = $2 AND a.classe_id IS NOT NULL AND a.annee_id = p.annee_id
            AND a.date_debut <= p.date_fin AND (a.date_fin IS NULL OR a.date_fin >= p.date_debut)
          ORDER BY a.date_debut DESC, a.id LIMIT 1",
    )
    .bind(etab)
    .bind(eleve)
    .bind(periode)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)
}

async fn est_pp_tx(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    acteur: Uuid,
    classe: Uuid,
    jour: NaiveDate,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM public.ent_service_enseignement s
                          JOIN public.ent_annee_scolaire y ON y.id = s.annee_id AND y.etablissement_id = s.etablissement_id
                         WHERE s.etablissement_id = $1 AND s.prof_user_id = $2 AND s.classe_id = $3
                           AND s.professeur_principal AND y.date_debut <= $4 AND y.date_fin >= $4
                           AND s.etat <> 'annule'
                           AND (s.du IS NULL OR s.du <= $4) AND (s.au IS NULL OR s.au >= $4))",
    )
    .bind(etab)
    .bind(acteur)
    .bind(classe)
    .bind(jour)
    .fetch_one(&mut **tx)
    .await
    .map_err(db)
}

fn motif_valide(m: &str) -> Result<String, EntDbError> {
    let n = m.trim().chars().count();
    if !(3..=500).contains(&n) {
        return Err(refus("motif de 3 à 500 caractères requis"));
    }
    texte_borne(m, 500)
}

fn dto_relance(r: &PgRow) -> Result<RelanceExterneDto, EntDbError> {
    Ok(RelanceExterneDto {
        id: r.try_get("id").map_err(db)?,
        enseignement_externe_id: r.try_get("enseignement_externe_id").map_err(db)?,
        periode_id: r.try_get("periode_id").map_err(db)?,
        classe_id: r.try_get("classe_id").map_err(db)?,
        jour: r.try_get("jour").map_err(db)?,
        echeance: r.try_get("echeance").map_err(db)?,
        canal: r.try_get("canal").map_err(db)?,
        message: r.try_get("message").map_err(db)?,
        par: r.try_get("par").map_err(db)?,
        le: r.try_get("le").map_err(db)?,
    })
}

fn dto_journal(r: &PgRow) -> Result<JournalEnseignementExterneDto, EntDbError> {
    Ok(JournalEnseignementExterneDto {
        id: r.try_get("id").map_err(db)?,
        au_avant: r.try_get("au_avant").map_err(db)?,
        au_apres: r.try_get("au_apres").map_err(db)?,
        organisme_libelle_avant: r.try_get("organisme_libelle_avant").map_err(db)?,
        organisme_libelle_apres: r.try_get("organisme_libelle_apres").map_err(db)?,
        referent_avant: r.try_get("referent_avant").map_err(db)?,
        referent_apres: r.try_get("referent_apres").map_err(db)?,
        motif: r.try_get("motif").map_err(db)?,
        par: r.try_get("par").map_err(db)?,
        le: r.try_get("le").map_err(db)?,
    })
}

/// Ce qu'il faut savoir d'un enseignement externe pour préparer ou tracer une relance.
struct EnseignementRelance {
    eleve_id: Uuid,
    matiere: String,
    organisme: String,
    organisme_libelle: Option<String>,
    referent: Option<String>,
    du: NaiveDate,
    au: Option<NaiveDate>,
    nom: String,
    prenom: String,
}

impl PgEnt {
    /// Droit sur les moyennes externes attendues et les relances : direction (`notes.corriger`, rend vrai) ou
    /// secrétariat (`livrets.exporter`, rend faux). Tout autre : refusé.
    async fn eva_v16_droit_externes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<bool, EntDbError> {
        Self::exiger_staff(role)?;
        if self
            .a_action_etablissement(etab, acteur, role, Action::NotesCorriger)
            .await?
        {
            return Ok(true);
        }
        if self
            .a_action_etablissement(etab, acteur, role, Action::LivretsExporter)
            .await?
        {
            return Ok(false);
        }
        Err(EntDbError::Forbidden)
    }

    pub(crate) async fn eva_v16_caches(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, EntDbError> {
        let profil = self.profil_champs(etab, acteur, role).await?;
        self.proteges_caches(etab, role, &profil, ids).await
    }

    /// Charge un enseignement externe pour une relance : droit d'abord (aucun oracle d'existence pour qui n'a pas le
    /// droit), puis existence, puis visibilité de l'élève.
    async fn eva_v16_charger_enseignement(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        enseignement: Uuid,
    ) -> Result<EnseignementRelance, EntDbError> {
        self.eva_v16_droit_externes(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "SELECT ens.eleve_id, m.libelle AS matiere, ens.organisme, ens.organisme_libelle, ens.referent, ens.du, ens.au,
                    el.nom, el.prenom
               FROM public.eva_enseignement_externe ens
               JOIN public.ent_matiere m ON m.id = ens.matiere_id AND m.etablissement_id = ens.etablissement_id
               JOIN public.ent_eleve el ON el.id = ens.eleve_id AND el.etablissement_id = ens.etablissement_id
              WHERE ens.etablissement_id = $1 AND ens.id = $2",
        )
        .bind(etab)
        .bind(enseignement)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let r = r.ok_or_else(introuvable)?;
        let e = EnseignementRelance {
            eleve_id: r.try_get("eleve_id").map_err(db)?,
            matiere: r.try_get("matiere").map_err(db)?,
            organisme: r.try_get("organisme").map_err(db)?,
            organisme_libelle: r.try_get("organisme_libelle").map_err(db)?,
            referent: r.try_get("referent").map_err(db)?,
            du: r.try_get("du").map_err(db)?,
            au: r.try_get("au").map_err(db)?,
            nom: r.try_get("nom").map_err(db)?,
            prenom: r.try_get("prenom").map_err(db)?,
        };
        self.exiger_eleve_visible(etab, acteur, role, e.eleve_id)
            .await?;
        Ok(e)
    }

    /// Classe, échéance et message préparé d'une relance, dans la transaction de l'appelant.
    async fn eva_v16_preparer_tx(
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        enseignement: Uuid,
        e: &EnseignementRelance,
        periode: Uuid,
    ) -> Result<RelancePrepareeDto, EntDbError> {
        let classe = classe_de_l_eleve_tx(tx, etab, e.eleve_id, periode)
            .await?
            .ok_or(refus("l'élève n'a pas de classe dans cette période"))?;
        let cp = classe_periode_tx(tx, etab, periode, classe).await?;
        if cp.debut > e.au.unwrap_or(NaiveDate::MAX) || cp.fin < e.du {
            return Err(refus(
                "la période est hors des dates de l'enseignement suivi ailleurs",
            ));
        }
        // Sans date d'arrêt fixée, la fin de la période fait l'échéance.
        let echeance = cp.date_arret.unwrap_or(cp.fin);
        let (objet, message) = message_relance(
            &e.prenom,
            &e.nom,
            &cp.libelle_classe,
            &e.matiere,
            &organisme_en_clair(&e.organisme, e.organisme_libelle.as_deref()),
            e.referent.as_deref(),
            &cp.libelle_periode,
            echeance,
        );
        Ok(RelancePrepareeDto {
            enseignement_externe_id: enseignement,
            periode_id: periode,
            classe_id: classe,
            echeance,
            destinataire: e.referent.clone(),
            objet,
            message,
        })
    }

    /// Moyennes externes attendues d'une classe pour une période (EVA-242, CE-67).
    pub async fn eva_v16_moyennes_attendues_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        periode: Uuid,
        classe: Uuid,
    ) -> Result<MoyennesAttenduesDto, EntDbError> {
        let direction = self.eva_v16_droit_externes(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cp = classe_periode_tx(&mut tx, etab, periode, classe).await?;
        let eleves = eleves_classe_tx(&mut tx, etab, &cp).await?;
        let lignes = sqlx::query(
            "SELECT ens.id, el.id AS eleve_id, el.nom, el.prenom, ens.matiere_id, m.libelle AS matiere, ens.organisme,
                    ens.organisme_libelle, ens.referent, ens.compte_moyenne_generale,
                    mo.statut, (mo.publiee_le IS NOT NULL) AS publiee,
                    (SELECT count(*) FROM public.eva_relance_externe r
                      WHERE r.etablissement_id = ens.etablissement_id AND r.enseignement_externe_id = ens.id
                        AND r.periode_id = $2) AS relances,
                    dr.le AS derniere_le, dr.jour AS derniere_jour, dr.canal AS derniere_canal
               FROM unnest($3::uuid[]) AS cl(eleve_id)
               JOIN public.ent_eleve el ON el.etablissement_id = $1 AND el.id = cl.eleve_id
               JOIN public.eva_enseignement_externe ens
                 ON ens.etablissement_id = $1 AND ens.eleve_id IN (SELECT eva_fiches_de_l_eleve($1, cl.eleve_id))
               JOIN public.ent_matiere m ON m.id = ens.matiere_id AND m.etablissement_id = ens.etablissement_id
               LEFT JOIN public.eva_moyenne_externe mo
                 ON mo.etablissement_id = ens.etablissement_id AND mo.enseignement_externe_id = ens.id AND mo.periode_id = $2
               LEFT JOIN LATERAL (
                    SELECT r.le, r.jour, r.canal FROM public.eva_relance_externe r
                     WHERE r.etablissement_id = ens.etablissement_id AND r.enseignement_externe_id = ens.id
                       AND r.periode_id = $2
                     ORDER BY r.le DESC, r.id LIMIT 1) dr ON true
              WHERE ens.du <= $5 AND (ens.au IS NULL OR ens.au >= $4)
              ORDER BY el.nom, el.prenom, el.id, m.libelle, ens.id",
        )
        .bind(etab)
        .bind(periode)
        .bind(&eleves)
        .bind(cp.debut)
        .bind(cp.fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let caches = self.eva_v16_caches(etab, acteur, role, &eleves).await?;
        let ouverte = cp.etat == "ouverte";
        let mut attendues = Vec::new();
        for r in &lignes {
            let eleve_id: Uuid = r.try_get("eleve_id").map_err(db)?;
            if caches.contains(&eleve_id) {
                continue;
            }
            let statut: Option<String> = r.try_get("statut").map_err(db)?;
            let etat = match statut.as_deref() {
                Some("moyenne" | "dispense") => "saisie",
                Some(_) => "en_attente",
                None => "manquante",
            };
            let derniere_jour: Option<NaiveDate> = r.try_get("derniere_jour").map_err(db)?;
            let (relancer, en_retard) = a_relancer(
                etat == "saisie",
                ouverte,
                cp.date_arret,
                jour,
                derniere_jour,
            );
            attendues.push(MoyenneAttendueDto {
                enseignement_externe_id: r.try_get("id").map_err(db)?,
                eleve_id,
                eleve_nom: r.try_get("nom").map_err(db)?,
                eleve_prenom: r.try_get("prenom").map_err(db)?,
                matiere_id: r.try_get("matiere_id").map_err(db)?,
                matiere: r.try_get("matiere").map_err(db)?,
                organisme: r.try_get("organisme").map_err(db)?,
                organisme_libelle: r.try_get("organisme_libelle").map_err(db)?,
                referent: r.try_get("referent").map_err(db)?,
                compte_moyenne_generale: r.try_get("compte_moyenne_generale").map_err(db)?,
                etat: etat.to_string(),
                statut: if direction { statut } else { None },
                publiee: r.try_get("publiee").map_err(db)?,
                derniere_relance_le: r
                    .try_get::<Option<DateTime<Utc>>, _>("derniere_le")
                    .map_err(db)?,
                derniere_relance_canal: r.try_get("derniere_canal").map_err(db)?,
                relances: r.try_get("relances").map_err(db)?,
                a_relancer: relancer,
                en_retard,
            });
        }
        Ok(MoyennesAttenduesDto {
            periode_id: periode,
            classe_id: classe,
            date_arret: cp.date_arret,
            etat_classe: cp.etat.clone(),
            jours_avant_arret: cp.date_arret.map(|a| (a - jour).num_days()),
            a_relancer: attendues.iter().filter(|a| a.a_relancer).count(),
            manquantes: attendues.iter().filter(|a| a.etat != "saisie").count(),
            attendues,
        })
    }

    /// Message de relance préparé pour un enseignement externe et une période (à relire avant envoi).
    pub async fn eva_v16_preparer_relance_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        enseignement: Uuid,
        periode: Uuid,
    ) -> Result<RelancePrepareeDto, EntDbError> {
        let e = self
            .eva_v16_charger_enseignement(etab, acteur, role, enseignement)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = Self::eva_v16_preparer_tx(&mut tx, etab, enseignement, &e, periode).await?;
        tx.commit().await.map_err(db)?;
        Ok(p)
    }

    /// Trace la relance d'un organisme, faite par la personne (EVA-242) : canal, message envoyé (à défaut, le message
    /// préparé), auteur, jour de l'établissement. Une relance par enseignement, période et jour ; une moyenne déjà saisie
    /// ne se relance pas.
    pub async fn eva_v16_tracer_relance_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        enseignement: Uuid,
        body: &TracerRelanceBody,
    ) -> Result<RelanceExterneDto, EntDbError> {
        let e = self
            .eva_v16_charger_enseignement(etab, acteur, role, enseignement)
            .await?;
        if !CANAUX_RELANCE.contains(&body.canal.as_str()) {
            return Err(refus(
                "canal inconnu : courriel, telephone, courrier ou autre",
            ));
        }
        let message_envoye = match body.message.as_deref() {
            Some(m) if !m.trim().is_empty() => {
                if !(3..=2000).contains(&m.trim().chars().count()) {
                    return Err(refus("message de 3 à 2 000 caractères"));
                }
                Some(texte_borne(m, 2000)?)
            }
            _ => None,
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Dates relues dans la transaction de la relance, verrou partagé : une clôture concurrente (`/modifier`) ne
        // passe pas entre la vérification des dates et l'écriture de la relance.
        let (du, au): (NaiveDate, Option<NaiveDate>) = sqlx::query_as(
            "SELECT du, au FROM public.eva_enseignement_externe WHERE etablissement_id = $1 AND id = $2 FOR SHARE",
        )
        .bind(etab)
        .bind(enseignement)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let e = EnseignementRelance { du, au, ..e };
        let p = Self::eva_v16_preparer_tx(&mut tx, etab, enseignement, &e, body.periode_id).await?;
        let saisie: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM public.eva_moyenne_externe WHERE etablissement_id = $1
                               AND enseignement_externe_id = $2 AND periode_id = $3 AND statut IN ('moyenne', 'dispense'))",
        )
        .bind(etab)
        .bind(enseignement)
        .bind(body.periode_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if saisie {
            return Err(conflit(
                "la moyenne de cette période est déjà saisie : aucune relance à tracer",
            ));
        }
        let message = message_envoye.unwrap_or(p.message);
        let id = Uuid::new_v4();
        let n = sqlx::query(
            "INSERT INTO public.eva_relance_externe (id, etablissement_id, enseignement_externe_id, periode_id, classe_id,
                                                     jour, echeance, canal, message, par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
             ON CONFLICT (etablissement_id, enseignement_externe_id, periode_id, jour) DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(enseignement)
        .bind(body.periode_id)
        .bind(p.classe_id)
        .bind(jour)
        .bind(p.echeance)
        .bind(&body.canal)
        .bind(&message)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit(
                "une relance est déjà tracée aujourd'hui pour cet enseignement et cette période",
            ));
        }
        let r = sqlx::query(
            "SELECT id, enseignement_externe_id, periode_id, classe_id, jour, echeance, canal, message, par, le
               FROM public.eva_relance_externe WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let d = dto_relance(&r)?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Relances tracées d'un enseignement externe (toutes périodes), de la plus récente à la plus ancienne.
    pub async fn eva_v16_relances_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        enseignement: Uuid,
    ) -> Result<Vec<RelanceExterneDto>, EntDbError> {
        self.eva_v16_charger_enseignement(etab, acteur, role, enseignement)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT id, enseignement_externe_id, periode_id, classe_id, jour, echeance, canal, message, par, le
               FROM public.eva_relance_externe WHERE etablissement_id = $1 AND enseignement_externe_id = $2
              ORDER BY le DESC, id",
        )
        .bind(etab)
        .bind(enseignement)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        rows.iter().map(dto_relance).collect()
    }

    /// Fait évoluer un enseignement externe (clôture, libellé de l'organisme, référent), avec un motif, et le
    /// journalise (ajout seul). Direction (`notes.corriger`). Un geste sans changement n'écrit rien et ne journalise rien.
    pub async fn eva_v16_modifier_enseignement_externe_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        enseignement: Uuid,
        body: &ModifierEnseignementExterneBody,
    ) -> Result<Vec<JournalEnseignementExterneDto>, EntDbError> {
        if !self.eva_v16_droit_externes(etab, acteur, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let motif = motif_valide(&body.motif)?;
        if body.rouvrir && body.au.is_some() {
            return Err(refus("rouvrir et clore dans le même geste"));
        }
        if body.effacer_referent && body.referent.is_some() {
            return Err(refus("effacer et remplacer le référent dans le même geste"));
        }
        let libelle = match body.organisme_libelle.as_deref() {
            Some(l) if !l.trim().is_empty() => Some(texte_borne(l, 160)?),
            Some(_) => return Err(refus("libellé de l'organisme vide")),
            None => None,
        };
        let referent = match body.referent.as_deref() {
            Some(l) if !l.trim().is_empty() => Some(texte_borne(l, 160)?),
            Some(_) => return Err(refus("référent vide : utiliser effacer_referent")),
            None => None,
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type Actuel = (
            Uuid,
            NaiveDate,
            Option<NaiveDate>,
            Option<String>,
            Option<String>,
        );
        let actuel: Option<Actuel> = sqlx::query_as(
            "SELECT eleve_id, du, au, organisme_libelle, referent FROM public.eva_enseignement_externe
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(enseignement)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((eleve, du, au, lib_avant, ref_avant)) = actuel else {
            return Err(introuvable());
        };
        tx.commit().await.map_err(db)?;
        self.exiger_eleve_visible(etab, acteur, role, eleve).await?;
        let au_apres = if body.rouvrir { None } else { body.au.or(au) };
        if au_apres.is_some_and(|a| a < du) {
            return Err(refus("la fin précède le début"));
        }
        let lib_apres = libelle.or_else(|| lib_avant.clone());
        let ref_apres = if body.effacer_referent {
            None
        } else {
            referent.or_else(|| ref_avant.clone())
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if au_apres != au || lib_apres != lib_avant || ref_apres != ref_avant {
            // Compare-et-écrit : on n'écrit que sur l'état lu (un geste concurrent fait échouer celui-ci).
            let n = sqlx::query(
                "UPDATE public.eva_enseignement_externe SET au = $3, organisme_libelle = $4, referent = $5
                  WHERE etablissement_id = $1 AND id = $2 AND au IS NOT DISTINCT FROM $6
                    AND organisme_libelle IS NOT DISTINCT FROM $7 AND referent IS NOT DISTINCT FROM $8",
            )
            .bind(etab)
            .bind(enseignement)
            .bind(au_apres)
            .bind(&lib_apres)
            .bind(&ref_apres)
            .bind(au)
            .bind(&lib_avant)
            .bind(&ref_avant)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            if n == 0 {
                return Err(conflit(
                    "l'enseignement a changé depuis votre lecture : relisez-le",
                ));
            }
            sqlx::query(
                "INSERT INTO public.eva_enseignement_externe_journal (id, etablissement_id, enseignement_externe_id,
                        au_avant, au_apres, organisme_libelle_avant, organisme_libelle_apres, referent_avant, referent_apres,
                        motif, par)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(enseignement)
            .bind(au)
            .bind(au_apres)
            .bind(&lib_avant)
            .bind(&lib_apres)
            .bind(&ref_avant)
            .bind(&ref_apres)
            .bind(&motif)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let v = Self::eva_v16_journal_tx(&mut tx, etab, enseignement).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    async fn eva_v16_journal_tx(
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        enseignement: Uuid,
    ) -> Result<Vec<JournalEnseignementExterneDto>, EntDbError> {
        let rows = sqlx::query(
            "SELECT id, au_avant, au_apres, organisme_libelle_avant, organisme_libelle_apres, referent_avant, referent_apres,
                    motif, par, le
               FROM public.eva_enseignement_externe_journal WHERE etablissement_id = $1 AND enseignement_externe_id = $2
              ORDER BY le DESC, id",
        )
        .bind(etab)
        .bind(enseignement)
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        rows.iter().map(dto_journal).collect()
    }

    /// Journal des évolutions d'un enseignement externe (direction et secrétariat).
    pub async fn eva_v16_journal_enseignement_externe_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        enseignement: Uuid,
    ) -> Result<Vec<JournalEnseignementExterneDto>, EntDbError> {
        self.eva_v16_charger_enseignement(etab, acteur, role, enseignement)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = Self::eva_v16_journal_tx(&mut tx, etab, enseignement).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ───────────────────────── Contrôle du baccalauréat ─────────────────────────

    /// Contrôle des moyennes annuelles des enseignements du baccalauréat (EVA-280, R-V45, R-29, CE-91) : lecture seule.
    pub async fn eva_v16_controle_bac_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        periode: Uuid,
        classe: Uuid,
    ) -> Result<ControleBacDto, EntDbError> {
        Self::exiger_staff(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let large = self
            .a_action_etablissement(etab, acteur, role, Action::PeriodesVerrouiller)
            .await?
            || self
                .a_action_etablissement(etab, acteur, role, Action::NotesCorriger)
                .await?;
        if !large && !est_pp_tx(&mut tx, etab, acteur, classe, jour).await? {
            return Err(EntDbError::Forbidden);
        }
        let cp = classe_periode_tx(&mut tx, etab, periode, classe).await?;
        let niveau: Option<(String, String)> = sqlx::query_as(
            "SELECT n.code, n.libelle FROM public.ent_classe c
               LEFT JOIN public.ent_mef m ON m.id = c.mef_id AND m.etablissement_id = c.etablissement_id
               JOIN public.ent_niveau n ON n.etablissement_id = c.etablissement_id AND n.id = COALESCE(c.niveau_id, m.niveau_id)
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(etab)
        .bind(classe)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let niveau = niveau
            .and_then(|(c, l)| niveau_bac(&c, &l))
            .map(str::to_string);
        let derniere_periode: bool = sqlx::query_scalar(
            "SELECT NOT EXISTS (
                SELECT 1 FROM public.ent_periode p JOIN public.ent_periode p2 ON p2.etablissement_id = p.etablissement_id
                   AND p2.periodisation_id IS NOT DISTINCT FROM p.periodisation_id AND p2.annee_id = p.annee_id
                   AND p2.date_debut > p.date_debut
                 WHERE p.etablissement_id = $1 AND p.id = $2)",
        )
        .bind(etab)
        .bind(periode)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let applicable = niveau.is_some() && derniere_periode;
        let mut manques = Vec::new();
        if applicable {
            manques = Self::eva_v16_manques_bac_tx(&mut tx, etab, &cp).await?;
        }
        tx.commit().await.map_err(db)?;
        let ids: Vec<Uuid> = manques.iter().map(|m: &ManqueBacDto| m.eleve_id).collect();
        let caches = self.eva_v16_caches(etab, acteur, role, &ids).await?;
        manques.retain(|m| !caches.contains(&m.eleve_id));
        Ok(ControleBacDto {
            periode_id: periode,
            classe_id: classe,
            applicable,
            niveau,
            derniere_periode,
            sans_remplacement: manques
                .iter()
                .filter(|m| !m.facultatif && m.remplacement.is_none())
                .count(),
            manques,
        })
    }

    pub(crate) async fn eva_v16_manques_bac_tx(
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        cp: &ClassePeriode,
    ) -> Result<Vec<ManqueBacDto>, EntDbError> {
        let periodes: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT p2.id, p2.date_debut FROM public.ent_periode p JOIN public.ent_periode p2 ON p2.etablissement_id = p.etablissement_id
                AND p2.periodisation_id IS NOT DISTINCT FROM p.periodisation_id AND p2.annee_id = p.annee_id
              WHERE p.etablissement_id = $1 AND p.id = $2 ORDER BY p2.date_debut",
        )
        .bind(etab)
        .bind(cp.periode_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        let (annee_debut, annee_fin): (NaiveDate, NaiveDate) = sqlx::query_as(
            "SELECT date_debut, date_fin FROM public.ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(cp.annee_id)
        .fetch_one(&mut **tx)
        .await
        .map_err(db)?;
        // Une dispense « de l'année » couvre de la première à la dernière période de la classe (cp est la dernière :
        // le contrôle n'est applicable que sur elle).
        let debut_annee_classe = periodes.first().map(|(_, d)| *d).unwrap_or(cp.debut);
        let mut manques = Vec::new();
        for eleve in eleves_classe_tx(tx, etab, cp).await? {
            // Moyenne annuelle présente dès qu'une période de l'année en a une (moteur unique de V1, moyennes
            // externes comptées comprises).
            // Décision de Florian du 2026-11-30 (contre-revue V16, E2 tranché) : une seule période notée vaut moyenne
            // annuelle pour le contrôle du baccalauréat ; un élève noté au S1 seulement n'est pas listé. Ne pas
            // durcir sans nouvelle décision (voir docs/socles/21_EVALUATIONS_V16_LIVRAISON.md, § 5).
            let mut avec_moyenne: HashSet<Uuid> = HashSet::new();
            for (p, _) in &periodes {
                let m = moyennes_tx(tx, etab, eleve, *p, false).await?;
                avec_moyenne.extend(
                    m.matieres
                        .iter()
                        .filter(|x| x.moyenne.exacte.is_some())
                        .map(|x| x.matiere_id),
                );
            }
            // Dispense d'enseignement ou inaptitude totale (EPS) couvrant toute l'année (de la première à la dernière
            // période), sur toutes les fiches de l'élève : aucune moyenne attendue. Une dispense de quelques jours ne
            // retire ni la matière ni, sans matière, l'élève entier (un faux positif vaut mieux qu'un oubli).
            let dispenses: Vec<Option<Uuid>> = sqlx::query_scalar(
                "SELECT matiere_id FROM public.eva_dispense_port
                  WHERE etablissement_id = $1 AND eleve_id IN (SELECT eva_fiches_de_l_eleve($1, $2))
                    AND nature IN ('dispense', 'inaptitude_totale')
                    AND retiree_le IS NULL AND du <= $3 AND (au IS NULL OR au >= $4)
                 UNION ALL
                 SELECT m.id FROM public.ent_san_inaptitude i
                   JOIN public.ent_matiere m ON m.etablissement_id = i.etablissement_id
                    AND (upper(COALESCE(m.code, '')) = 'EPS' OR lower(btrim(m.libelle)) LIKE 'eps%'
                         OR lower(btrim(m.libelle)) LIKE 'éducation physique%')
                  WHERE i.etablissement_id = $1 AND i.eleve_id IN (SELECT eva_fiches_de_l_eleve($1, $2))
                    AND i.matiere = 'eps' AND i.nature = 'totale'
                    AND i.du <= $3 AND i.au >= $4 AND (i.levee_le IS NULL OR i.levee_le > $4)",
            )
            .bind(etab)
            .bind(eleve)
            .bind(debut_annee_classe)
            .bind(cp.fin)
            .fetch_all(&mut **tx)
            .await
            .map_err(db)?;
            if dispenses.iter().any(Option::is_none) {
                continue;
            }
            // Enseignements suivis : le public du cours au dernier jour, sans court-circuit par la classe du cours.
            // `ent_public_cours_jour` tient les exclusions, la fermeture du cours et la sortie de l'élève ; les cours
            // de classe y figurent pour les élèves affectés à la classe ce jour-là.
            let suivis: Vec<(Uuid, String, bool)> = sqlx::query_as(
                "SELECT co.matiere_id, mt.libelle, bool_and(COALESCE(o.modalite, 'commun') = 'option_facultative')
                   FROM public.ent_cours co
                   JOIN public.ent_matiere mt ON mt.id = co.matiere_id AND mt.etablissement_id = co.etablissement_id
                   LEFT JOIN public.ent_offre_enseignement o ON o.id = co.offre_id AND o.etablissement_id = co.etablissement_id
                  WHERE co.etablissement_id = $1 AND co.annee_id = $2 AND co.matiere_id IS NOT NULL
                    AND COALESCE(o.modalite, 'commun') NOT IN ('dispositif', 'accompagnement', 'autre')
                    AND EXISTS (SELECT 1 FROM public.ent_public_cours_jour($1, $3, co.id, NULL, $4))
                  GROUP BY co.matiere_id, mt.libelle
                  ORDER BY mt.libelle, co.matiere_id",
            )
            .bind(etab)
            .bind(cp.annee_id)
            .bind(cp.fin)
            .bind(eleve)
            .fetch_all(&mut **tx)
            .await
            .map_err(db)?;
            // Enseignements suivis ailleurs dans l'année (CNED, autre lycée…) : ceux dont la moyenne externe vaut
            // moyenne de matière sont attendus comme les autres (CE-67).
            let externes: Vec<(Uuid, String, bool)> = sqlx::query_as(
                "SELECT DISTINCT ens.matiere_id, mt.libelle, ens.compte_moyenne_generale
                   FROM public.eva_enseignement_externe ens
                   JOIN public.ent_matiere mt ON mt.id = ens.matiere_id AND mt.etablissement_id = ens.etablissement_id
                  WHERE ens.etablissement_id = $1 AND ens.eleve_id IN (SELECT eva_fiches_de_l_eleve($1, $2))
                    AND ens.du <= $4 AND (ens.au IS NULL OR ens.au >= $3)",
            )
            .bind(etab)
            .bind(eleve)
            .bind(annee_debut)
            .bind(annee_fin)
            .fetch_all(&mut **tx)
            .await
            .map_err(db)?;
            let remplacements: HashMap<Uuid, String> = sqlx::query_as::<_, (Uuid, String)>(
                "SELECT DISTINCT ON (co.matiere_id) co.matiere_id, r.etat
                   FROM public.eva_rattrapage r
                   JOIN public.eva_evaluation ev ON ev.id = r.evaluation_id AND ev.etablissement_id = r.etablissement_id
                   JOIN public.ent_cours co ON co.id = ev.cours_id AND co.etablissement_id = ev.etablissement_id
                  WHERE r.etablissement_id = $1 AND r.eleve_id = $2 AND r.nature = 'remplacement' AND r.etat <> 'annule'
                    AND co.annee_id = $3 AND co.matiere_id IS NOT NULL
                  ORDER BY co.matiere_id, r.cree_le DESC, r.id",
            )
            .bind(etab)
            .bind(eleve)
            .bind(cp.annee_id)
            .fetch_all(&mut **tx)
            .await
            .map_err(db)?
            .into_iter()
            .collect();
            let externes_matieres: HashSet<Uuid> = externes.iter().map(|(m, _, _)| *m).collect();
            let mut vus: HashSet<Uuid> = HashSet::new();
            let candidats = suivis.into_iter().chain(
                externes
                    .into_iter()
                    .filter(|(_, _, compte)| *compte)
                    .map(|(m, l, _)| (m, l, false)),
            );
            for (matiere, libelle, facultatif) in candidats {
                if !vus.insert(matiere)
                    || avec_moyenne.contains(&matiere)
                    || dispenses.contains(&Some(matiere))
                {
                    continue;
                }
                manques.push(ManqueBacDto {
                    eleve_id: eleve,
                    matiere_id: matiere,
                    matiere: libelle,
                    facultatif,
                    externe: externes_matieres.contains(&matiere),
                    remplacement: remplacements.get(&matiere).cloned(),
                });
            }
        }
        Ok(manques)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn niveaux_du_baccalaureat() {
        assert_eq!(niveau_bac("1RE", "Première générale"), Some("premiere"));
        assert_eq!(niveau_bac("1G", ""), Some("premiere"));
        assert_eq!(niveau_bac("", "1ère STMG"), Some("premiere"));
        assert_eq!(niveau_bac("TLE", "Terminale"), Some("terminale"));
        assert_eq!(niveau_bac("X", "Terminale générale"), Some("terminale"));
        // Voie professionnelle, CAP, collège, premier degré : hors contrôle.
        assert_eq!(niveau_bac("1PRO", "Première professionnelle"), None);
        assert_eq!(niveau_bac("TCAP", "Terminale CAP"), None);
        assert_eq!(niveau_bac("3E", "3e"), None);
        assert_eq!(niveau_bac("CE1", "CE1"), None);
        assert_eq!(niveau_bac("2NDE", "Seconde"), None);
        // « Premières » ou « Terminales » comme début d'un autre mot ne trompent pas.
        assert_eq!(niveau_bac("", "Terminaleux"), None);
    }

    #[test]
    fn niveau_bac_pro_et_cap_comme_mots() {
        // « pro » ou « cap » dans un autre mot du libellé ne sortent pas la classe du contrôle.
        assert_eq!(
            niveau_bac("X", "Terminale générale – approfondissement"),
            Some("terminale")
        );
        assert_eq!(
            niveau_bac("X", "Première – parcours projet"),
            Some("premiere")
        );
        assert_eq!(niveau_bac("", "1re capacitaire"), Some("premiere"));
        // Voie professionnelle et CAP, par le mot ou par le code : toujours exclus.
        assert_eq!(niveau_bac("X", "Première professionnelle"), None);
        assert_eq!(niveau_bac("X", "Terminale pro"), None);
        assert_eq!(niveau_bac("X", "Terminale CAP"), None);
        assert_eq!(niveau_bac("1PRO", "Première"), None);
        assert_eq!(niveau_bac("TCAP", "Terminale"), None);
    }

    #[test]
    fn fenetre_de_relance() {
        let arret = Some(d(2032, 3, 20));
        // Saisie : jamais à relancer.
        assert_eq!(
            a_relancer(true, true, arret, d(2032, 3, 10), None),
            (false, false)
        );
        // Avant J-15 : rien.
        assert_eq!(
            a_relancer(false, true, arret, d(2032, 3, 4), None),
            (false, false)
        );
        // J-15 pile : à relancer.
        assert_eq!(
            a_relancer(false, true, arret, d(2032, 3, 5), None),
            (true, false)
        );
        // Relancée dans la fenêtre : plus à relancer ; relancée avant la fenêtre : à relancer.
        assert_eq!(
            a_relancer(false, true, arret, d(2032, 3, 12), Some(d(2032, 3, 6))),
            (false, false)
        );
        assert_eq!(
            a_relancer(false, true, arret, d(2032, 3, 12), Some(d(2032, 2, 1))),
            (true, false)
        );
        // Après l'arrêt : en retard, à relancer tous les sept jours.
        assert_eq!(
            a_relancer(false, true, arret, d(2032, 3, 22), Some(d(2032, 3, 18))),
            (false, true)
        );
        assert_eq!(
            a_relancer(false, true, arret, d(2032, 3, 25), Some(d(2032, 3, 18))),
            (true, true)
        );
        // Classe arrêtée avant la date : en retard.
        assert_eq!(
            a_relancer(false, false, arret, d(2032, 3, 12), Some(d(2032, 3, 10))),
            (false, true)
        );
        // Sans date d'arrêt : jamais « à relancer » d'office.
        assert_eq!(
            a_relancer(false, true, None, d(2032, 3, 12), None),
            (false, false)
        );
    }

    #[test]
    fn message_de_relance_a_l_etat_civil_et_a_la_date() {
        let (objet, message) = message_relance(
            "Léa",
            "Martin",
            "1re B",
            "Allemand",
            "auprès du CNED",
            Some("M. Dupont"),
            "Trimestre 2",
            d(2032, 3, 20),
        );
        assert_eq!(objet, "Moyenne en Allemand de Léa Martin : Trimestre 2");
        assert!(message.starts_with("Bonjour M. Dupont,"));
        assert!(message.contains("suit l'enseignement « Allemand » auprès du CNED."));
        assert!(message.contains("20/03/2032"));
        assert!(message.contains("1re B"));
        assert_eq!(
            organisme_en_clair("conservatoire", None),
            "au conservatoire"
        );
        assert_eq!(
            organisme_en_clair("cned", Some("CNED de Rouen")),
            "auprès de « CNED de Rouen »"
        );
    }
}
