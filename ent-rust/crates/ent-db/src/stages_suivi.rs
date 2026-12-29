//! Socle 39 (stages), suivi pendant le stage (premier morceau des lots ST3 et ST5, `39_STAGES.md` §13 et §14).
//!
//! * **Tuteur sans compte** : un lien personnel (jeton haché, valable la durée du stage plus 15 jours) lui permet de
//!   confirmer la présence, de signaler une absence, un retard ou un incident, et de **proposer** un positionnement
//!   sur les compétences choisies par le référent. Jamais de note.
//! * **Élève** : « j'ai un problème » (référent) ou signalement protégé (référent et direction seuls).
//! * **Référent** (et `stages.preparer`) : traite les signalements, demande l'évaluation, la valide. La validation,
//!   et elle seule, écrit des positionnements de source `pfmp` au socle 22.

use chrono::{DateTime, Duration, NaiveDate, NaiveTime, Utc};
use ent_auth::Action;
use ent_types::stages::*;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::competences_c2::{
    c2_echelle_de_l_element, c2_evenement, c2_exiger_periode_ouverte, types,
};
use crate::documents::CONVENTION_STAGE;
use crate::documents_natures::{titulaires_destinataires, vue_titulaires};
use crate::documents_signature::sha256_hex;
use crate::documents_signature_repo::jour_etab;
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::stage_repo::ecriture;
use crate::stages_abri::{abri_actif, mettre_a_l_abri_tx, refus_abri};
use crate::stages_st1::{evenement, fin, introuvable, personne_de, tenant};
use crate::stages_st1b::{charger, journaliser};
use crate::tenant_tx::TenantTx;

type R<T> = Result<T, EntDbError>;

/// Le lien du tuteur reste valable ce nombre de jours après la fin du stage.
const JOURS_APRES_STAGE: i64 = 15;
/// Au-delà, plus rien de neuf n'est accepté tant que rien n'est traité : un lien ne doit pas pouvoir noyer le suivi.
const MAX_A_TRAITER: i64 = 30;
const MAX_COMPETENCES: usize = 60;

const EV_SIGNALEMENT: &str = "stages.signalement";
const EV_EVALUATION_PROPOSEE: &str = "stages.evaluation_proposee";
const EV_EVALUE: &str = "stages.evalue";

/// États du dossier pendant lesquels le suivi est ouvert.
pub(crate) const ETATS_SUIVI: [&str; 6] = [
    "signe",
    "en_cours",
    "interrompu",
    "termine",
    "evalue",
    "clos",
];

fn refus(nature: RefusMetier, message: &'static str) -> EntDbError {
    EntDbError::Refus(nature, message)
}

fn jour_fr(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

pub(crate) fn texte(s: Option<&str>, max: usize, message: &'static str) -> R<Option<String>> {
    let s = s.map(str::trim).filter(|s| !s.is_empty());
    if s.is_some_and(|s| s.chars().count() > max) {
        return Err(refus(RefusMetier::Invalide, message));
    }
    Ok(s.map(str::to_string))
}

/// Ce qu'il faut du dossier pour décider des droits.
pub(crate) struct Dossier {
    pub(crate) eleve_id: Uuid,
    pub(crate) etat: String,
    pub(crate) du: Option<NaiveDate>,
    pub(crate) au: Option<NaiveDate>,
    referent: Option<Uuid>,
    tuteur: Option<Uuid>,
}

async fn dossier(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> R<Dossier> {
    let l: Option<(
        Uuid,
        String,
        Option<NaiveDate>,
        Option<NaiveDate>,
        Option<Uuid>,
        Option<Uuid>,
    )> = sqlx::query_as(
        "SELECT eleve_id, etat, du, au, referent_personne_id, tuteur_contact_id
           FROM ent_stage WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(ecriture)?;
    let (eleve_id, etat, du, au, referent, tuteur) = l.ok_or_else(introuvable)?;
    Ok(Dossier {
        eleve_id,
        etat,
        du,
        au,
        referent,
        tuteur,
    })
}

/// Nom de l'élève et de l'organisme.
async fn charger_fiche(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> R<(String, String)> {
    let f = charger(conn, etab, id).await?;
    Ok((
        format!("{} {}", f.eleve_prenom, f.eleve_nom),
        f.organisme.unwrap_or_default(),
    ))
}

/// Le droit de l'appelant sur un dossier.
#[derive(Clone, Copy)]
pub(crate) struct Droits {
    /// Référent ou `stages.preparer` : traite, envoie le lien, demande l'évaluation.
    pub(crate) suivre: bool,
    /// Référent ou direction (`stages.parametrer`) : valide l'évaluation, lit les signalements protégés.
    pub(crate) valider: bool,
    /// `suivre` ou lecture des stages à l'établissement.
    pub(crate) lire: bool,
}

async fn signalements(
    conn: &mut PgConnection,
    etab: Uuid,
    stage: Uuid,
    proteges: bool,
    tuteur_seul: bool,
) -> R<Vec<SignalementStageDto>> {
    let l = sqlx::query(
        "SELECT id, type, auteur, jour, heure, motif, etat, traite_note FROM ent_stage_signalement
          WHERE etablissement_id = $1 AND stage_id = $2 AND ($3 OR type <> 'protege') AND (NOT $4 OR auteur = 'tuteur')
          ORDER BY cree_le DESC LIMIT 200",
    )
    .bind(etab)
    .bind(stage)
    .bind(proteges)
    .bind(tuteur_seul)
    .fetch_all(conn)
    .await
    .map_err(ecriture)?;
    Ok(l.iter()
        .map(|r| {
            // Une demande d'aide se voit (quelqu'un doit agir), son texte reste au référent et à la direction.
            let reserve = !proteges && r.get::<String, _>("type") == "aide";
            SignalementStageDto {
                id: r.get("id"),
                stage_id: stage,
                type_signalement: r.get("type"),
                auteur: r.get("auteur"),
                jour: r.get("jour"),
                heure: r.get("heure"),
                motif: if reserve { None } else { r.get("motif") },
                etat: r.get("etat"),
                // La note de traitement est interne à l'établissement.
                traite_note: if tuteur_seul || reserve {
                    None
                } else {
                    r.get("traite_note")
                },
            }
        })
        .collect())
}

async fn niveaux_de(conn: &mut PgConnection, echelle: &str) -> R<Vec<NiveauPositionnementDto>> {
    let l: Vec<(String, String)> = sqlx::query_as(
        "SELECT n.code, n.libelle FROM ref_cmp_echelle_niveau n JOIN ref_cmp_echelle e ON e.id = n.echelle_id
          WHERE e.code = $1 ORDER BY n.rang",
    )
    .bind(echelle)
    .fetch_all(conn)
    .await
    .map_err(ecriture)?;
    Ok(l.into_iter()
        .map(|(code, libelle)| NiveauPositionnementDto { code, libelle })
        .collect())
}

/// L'évaluation d'un dossier. Pour le tuteur (`tuteur`), ni la validation ni le bilan ne sont montrés.
async fn evaluation(
    conn: &mut PgConnection,
    etab: Uuid,
    stage: Uuid,
    eleve: Uuid,
    tuteur: bool,
) -> R<Option<EvaluationStageDto>> {
    let e: Option<(Uuid, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, etat, commentaire_tuteur, bilan_referent FROM ent_stage_evaluation
          WHERE etablissement_id = $1 AND stage_id = $2",
    )
    .bind(etab)
    .bind(stage)
    .fetch_optional(&mut *conn)
    .await
    .map_err(ecriture)?;
    let Some((id, etat, commentaire_tuteur, bilan)) = e else {
        return Ok(None);
    };
    let l: Vec<(Uuid, String, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT x.element_id, c.code, c.libelle_officiel, x.niveau_tuteur, x.niveau_valide
           FROM ent_stage_evaluation_ligne x
           JOIN cmp_element c ON c.etablissement_id = x.etablissement_id AND c.id = x.element_id
          WHERE x.etablissement_id = $1 AND x.evaluation_id = $2 ORDER BY x.ordre",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(ecriture)?;
    let jour = jour_etab(conn, etab).await?;
    let mut lignes = Vec::with_capacity(l.len());
    for (element_id, code, libelle, niveau_tuteur, niveau_valide) in l {
        let echelle = c2_echelle_de_l_element(conn, etab, element_id, eleve, jour).await?;
        lignes.push(LigneEvaluationStageDto {
            element_id,
            code,
            libelle,
            echelle: niveaux_de(conn, &echelle).await?,
            niveau_tuteur,
            niveau_valide: if tuteur { None } else { niveau_valide },
        });
    }
    Ok(Some(EvaluationStageDto {
        etat,
        lignes,
        commentaire_tuteur,
        bilan_referent: if tuteur { None } else { bilan },
    }))
}

/// Enregistre un signalement et renvoie son identifiant. `None` : la présence du jour est déjà confirmée.
#[allow(clippy::too_many_arguments)]
async fn inscrire(
    conn: &mut TenantTx<'_>,
    etab: Uuid,
    stage: Uuid,
    d: &Dossier,
    type_signalement: &str,
    auteur: &str,
    user: Option<Uuid>,
    jour: Option<NaiveDate>,
    heure: Option<NaiveTime>,
    motif: Option<&str>,
) -> R<Option<(Uuid, NaiveDate)>> {
    // Des faits se disent souvent après la rupture ou la clôture : l'appel de l'élève reste toujours ouvert.
    let appel = matches!(type_signalement, "aide" | "protege");
    let ouvert = ETATS_SUIVI.contains(&d.etat.as_str()) && d.etat != "clos";
    if !(ouvert || appel && matches!(d.etat.as_str(), "rompu" | "clos")) {
        return Err(refus(
            RefusMetier::Conflit,
            "ce stage n'est pas en cours de suivi",
        ));
    }
    let motif = texte(
        motif,
        1000,
        "le texte est trop long (1 000 caractères au plus)",
    )?;
    if motif.is_none() && matches!(type_signalement, "incident" | "aide" | "protege") {
        return Err(refus(
            RefusMetier::Invalide,
            "dites en quelques mots ce qui se passe",
        ));
    }
    let aujourdhui = jour_etab(&mut *conn, etab).await?;
    let jour = jour.unwrap_or(aujourdhui);
    if matches!(type_signalement, "absence" | "retard" | "presence_ok")
        && (d.du.is_none_or(|du| jour < du) || d.au.is_none_or(|au| jour > au))
    {
        return Err(refus(
            RefusMetier::Invalide,
            "ce jour n'est pas dans les dates du stage",
        ));
    }
    if type_signalement == "presence_ok" && jour > aujourdhui {
        return Err(refus(
            RefusMetier::Invalide,
            "ce jour n'est pas encore passé",
        ));
    }
    let (ouverts, deja): (i64, bool) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE etat = 'a_traiter'),
                COALESCE(bool_or(type = 'presence_ok' AND jour = $3), false)
           FROM ent_stage_signalement WHERE etablissement_id = $1 AND stage_id = $2",
    )
    .bind(etab)
    .bind(stage)
    .bind(jour)
    .fetch_one(&mut **conn)
    .await
    .map_err(ecriture)?;
    if type_signalement == "presence_ok" && deja {
        return Ok(None);
    }
    // Un appel à l'aide ou un signalement protégé n'est jamais refusé pour un compteur.
    if ouverts >= MAX_A_TRAITER && !matches!(type_signalement, "aide" | "protege" | "presence_ok") {
        return Err(refus(
            RefusMetier::Conflit,
            "trop de signalements attendent une réponse : appelez l'établissement",
        ));
    }
    let id = Uuid::new_v4();
    // « Tout va bien » n'attend rien de personne.
    let traite = type_signalement == "presence_ok";
    sqlx::query(
        "INSERT INTO ent_stage_signalement
            (id, etablissement_id, stage_id, type, auteur, auteur_user_id, jour, heure, motif, etat, traite_le)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, CASE WHEN $10 THEN 'traite' ELSE 'a_traiter' END,
                 CASE WHEN $10 THEN now() END)",
    )
    .bind(id)
    .bind(etab)
    .bind(stage)
    .bind(type_signalement)
    .bind(auteur)
    .bind(user)
    .bind(jour)
    .bind(heure)
    .bind(motif)
    .bind(traite)
    .execute(&mut **conn)
    .await
    .map_err(ecriture)?;
    evenement(
        conn,
        etab,
        EV_SIGNALEMENT,
        stage,
        user.unwrap_or_else(Uuid::nil),
        // Le type d'un signalement protégé ne circule pas hors de sa table.
        serde_json::json!({ "stage_id": stage, "signalement_id": id }),
    )
    .await?;
    Ok(Some((id, jour)))
}

impl PgEnt {
    pub(crate) async fn droits_suivi(&self, a: &Acteur<'_>, stage: Uuid) -> R<(Dossier, Droits)> {
        let etab = a.etablissement_id;
        let preparer = self
            .a_action_etablissement(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        let direction = self
            .a_action_etablissement(etab, a.user_id, a.role, Action::StagesParametrer)
            .await?;
        let lecteur = self
            .peut_lire_stages_etablissement(etab, a.user_id, a.role)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let d = dossier(&mut tx, etab, stage).await?;
        let moi = personne_de(&mut tx, etab, a.user_id).await?;
        fin(tx).await?;
        let referent = moi.is_some() && moi == d.referent;
        let droits = Droits {
            suivre: referent || preparer,
            valider: referent || direction,
            lire: referent || preparer || direction || lecteur,
        };
        Ok((d, droits))
    }

    /// Adresses à prévenir : le référent, la famille (autorité parentale) quand `famille`, la direction quand
    /// `direction` ou quand le dossier n'a pas de référent.
    async fn adresses_suivi(
        &self,
        etab: Uuid,
        d: &Dossier,
        famille: bool,
        direction: bool,
    ) -> R<Vec<String>> {
        let mut tx = tenant(self.pool(), etab).await?;
        let mut personnes: Vec<Uuid> = d.referent.into_iter().collect();
        let direction = if direction || d.referent.is_none() {
            self.porteurs_du_droit_conn(&mut tx, etab, Action::StagesParametrer)
                .await?
        } else {
            Vec::new()
        };
        if famille {
            let jour = jour_etab(&mut tx, etab).await?;
            let t = titulaires_destinataires(
                &mut tx,
                etab,
                d.eleve_id,
                jour,
                vue_titulaires(CONVENTION_STAGE.code, None),
            )
            .await?;
            personnes.extend(t.iter().filter_map(|x| x.personne_id));
        }
        let l: Vec<(Option<String>,)> = sqlx::query_as(
            "SELECT COALESCE(NULLIF(p.email, ''), u.email) FROM ent_personne p
               LEFT JOIN ent_user u ON u.id = p.user_id
              WHERE p.etablissement_id = $1 AND p.id = ANY($2)
             UNION ALL SELECT email FROM ent_user WHERE id = ANY($3)",
        )
        .bind(etab)
        .bind(&personnes)
        .bind(&direction)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        let mut v: Vec<String> = l
            .into_iter()
            .filter_map(|(e,)| e)
            .filter(|e| e.contains('@'))
            .collect();
        v.sort();
        v.dedup();
        Ok(v)
    }

    /// Prévient par courriel après un signalement. Le message ne porte jamais le texte saisi.
    async fn prevenir_signalement(
        &self,
        etab: Uuid,
        stage: Uuid,
        type_signalement: &str,
        jour: NaiveDate,
    ) {
        if type_signalement == "presence_ok" {
            return;
        }
        let r: R<()> = async {
            let mut tx = tenant(self.pool(), etab).await?;
            let d = dossier(&mut tx, etab, stage).await?;
            let fiche = charger(&mut tx, etab, stage).await?;
            fin(tx).await?;
            let eleve = format!("{} {}", fiche.eleve_prenom, fiche.eleve_nom);
            let ecole = self.nom_etablissement_document(etab).await?;
            let famille = matches!(type_signalement, "absence" | "retard");
            // L'écran de l'élève le promet : un signalement protégé est lu du référent et de la direction.
            let direction = matches!(type_signalement, "protege" | "aide" | "incident");
            let objet = match type_signalement {
                "absence" => format!("Stage de {eleve} : absence signalée le {}", jour_fr(jour)),
                "retard" => format!("Stage de {eleve} : retard signalé le {}", jour_fr(jour)),
                "incident" => format!("Stage de {eleve} : incident signalé"),
                "aide" => format!("Stage de {eleve} : une demande d'aide vous attend"),
                _ => "Un signalement vous attend dans l'ENT".to_string(),
            };
            let corps = if type_signalement == "protege" {
                format!("Bonjour,\n\nUn signalement protégé vous attend dans l'ENT, rubrique Stages. Les accès en ligne de l'organisme pour ce stage sont suspendus et rien ne lui a été envoyé.\n\n{ecole}\n")
            } else {
                format!("Bonjour,\n\n{objet}.\nLe détail est dans l'ENT, rubrique Stages.\n\n{ecole}\n")
            };
            let mut adresses = self.adresses_suivi(etab, &d, famille, direction).await?;
            if type_signalement == "protege" {
                // STG-333 : la direction et l'astreinte sont prévenues tout de suite, à toute heure.
                adresses.extend(self.adresses_abri(etab).await?);
                adresses.sort();
                adresses.dedup();
            }
            for adresse in adresses {
                self.courriel(&adresse, &objet, corps.clone(), Vec::new()).await;
            }
            Ok(())
        }
        .await;
        if let Err(e) = r {
            tracing::warn!("stages : signalement enregistré, courriel non parti : {e}");
        }
    }

    // ───────────────────────── Lien du tuteur ─────────────────────────

    /// Crée un lien neuf (les précédents ne valent plus) et l'envoie au tuteur du dossier.
    pub(crate) async fn envoyer_lien_tuteur(
        &self,
        etab: Uuid,
        stage: Uuid,
        par: Option<Uuid>,
        base_url: &str,
    ) -> R<()> {
        if base_url.trim().is_empty() || !self.mailer().is_ready() {
            return Err(EntDbError::EnvoiImpossible);
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let d = dossier(&mut tx, etab, stage).await?;
        if !ETATS_SUIVI.contains(&d.etat.as_str()) || d.etat == "clos" {
            return Err(refus(
                RefusMetier::Conflit,
                "le lien du tuteur s'envoie une fois la convention signée",
            ));
        }
        let au =
            d.au.ok_or_else(|| refus(RefusMetier::Conflit, "le dossier n'a pas de dates"))?;
        // R-SG28 : rien ne part vers l'organisme d'un stage mis à l'abri.
        if abri_actif(&mut tx, etab, stage).await? {
            return Err(refus_abri());
        }
        let tuteur = d
            .tuteur
            .ok_or_else(|| refus(RefusMetier::Conflit, "le dossier n'a pas de tuteur"))?;
        let contact: Option<(Option<String>,)> = sqlx::query_as(
            "SELECT email FROM ent_entreprise_contact WHERE etablissement_id = $1 AND id = $2 AND actif",
        )
        .bind(etab)
        .bind(tuteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let adresse = contact.and_then(|c| c.0).ok_or_else(|| {
            refus(
                RefusMetier::Conflit,
                "le tuteur n'a pas d'adresse électronique",
            )
        })?;
        let expire: DateTime<Utc> = (au + Duration::days(JOURS_APRES_STAGE + 1))
            .and_time(NaiveTime::MIN)
            .and_utc();
        if expire <= Utc::now() {
            return Err(refus(
                RefusMetier::Conflit,
                "ce stage est trop ancien pour un nouveau lien",
            ));
        }
        sqlx::query(
            "UPDATE ent_stage_lien_tuteur SET revoque_le = now()
              WHERE etablissement_id = $1 AND stage_id = $2 AND revoque_le IS NULL",
        )
        .bind(etab)
        .bind(stage)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        let jeton = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let lien = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_stage_lien_tuteur (id, etablissement_id, stage_id, contact_id, jeton_sha256, expire_le, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(lien)
        .bind(etab)
        .bind(stage)
        .bind(tuteur)
        .bind(sha256_hex(jeton.as_bytes()))
        .bind(expire)
        .bind(par)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        let fiche = charger(&mut tx, etab, stage).await?;
        fin(tx).await?;
        let eleve = format!("{} {}", fiche.eleve_prenom, fiche.eleve_nom);
        let ecole = self.nom_etablissement_document(etab).await?;
        let base = base_url.trim_end_matches('/');
        let parti = self
            .courriel(
                &adresse,
                &format!("Suivi du stage de {eleve}"),
                format!(
                    "Bonjour,\n\nVous êtes le tuteur de {eleve} pendant son stage. Ce lien personnel vous permet de signaler une absence ou un retard, de nous alerter, et de donner votre avis en fin de stage :\n{base}/web/suivi-stage/{jeton}?e={etab}\n\nNe le transférez pas.\n\n{ecole}\n"
                ),
                Vec::new(),
            )
            .await;
        if !parti {
            return Err(EntDbError::EnvoiImpossible);
        }
        let mut tx = tenant(self.pool(), etab).await?;
        sqlx::query("UPDATE ent_stage_lien_tuteur SET envoye_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(lien)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        fin(tx).await?;
        Ok(())
    }

    pub async fn envoyer_lien_tuteur_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        base_url: &str,
    ) -> R<()> {
        let (_, droits) = self.droits_suivi(a, stage).await?;
        if !droits.suivre {
            return Err(EntDbError::Forbidden);
        }
        self.envoyer_lien_tuteur(a.etablissement_id, stage, Some(a.user_id), base_url)
            .await
    }

    /// Le jeton tient lieu d'identité : valable, non révoqué, et toujours celui du tuteur en place.
    pub(crate) async fn resoudre_lien_tuteur(&self, etab: Uuid, jeton: &str) -> R<(Uuid, Dossier)> {
        if jeton.len() != 64 || !jeton.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(introuvable());
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let l: Option<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT l.stage_id, l.contact_id FROM ent_stage_lien_tuteur l
               JOIN ent_entreprise_contact c ON c.etablissement_id = l.etablissement_id AND c.id = l.contact_id AND c.actif
              WHERE l.etablissement_id = $1 AND l.jeton_sha256 = $2 AND l.revoque_le IS NULL AND l.expire_le > now()",
        )
        .bind(etab)
        .bind(sha256_hex(jeton.as_bytes()))
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (stage, contact) = l.ok_or_else(introuvable)?;
        let d = dossier(&mut tx, etab, stage).await?;
        // Mise à l'abri : la page, les signalements, l'évaluation et l'attestation se ferment d'un coup (même 404).
        let abri = abri_actif(&mut tx, etab, stage).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        fin(tx).await?;
        // Un stage raccourci depuis l'envoi raccourcit aussi le lien.
        let echu =
            d.au.is_none_or(|au| jour > au + Duration::days(JOURS_APRES_STAGE));
        if abri || d.tuteur != Some(contact) || !ETATS_SUIVI.contains(&d.etat.as_str()) || echu {
            return Err(introuvable());
        }
        Ok((stage, d))
    }

    pub async fn lien_tuteur_lire(&self, etab: Uuid, jeton: &str) -> R<LienTuteurDto> {
        let (stage, d) = self.resoudre_lien_tuteur(etab, jeton).await?;
        let ecole = self.nom_etablissement_document(etab).await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let fiche = charger(&mut tx, etab, stage).await?;
        let referent: Option<(String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT p.nom, p.prenom, COALESCE(NULLIF(p.email, ''), u.email) FROM ent_personne p
               LEFT JOIN ent_user u ON u.id = p.user_id
              WHERE p.etablissement_id = $1 AND p.id = $2",
        )
        .bind(etab)
        .bind(d.referent)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let mes = signalements(&mut tx, etab, stage, false, true).await?;
        let eval = evaluation(&mut tx, etab, stage, d.eleve_id, true).await?;
        fin(tx).await?;
        Ok(LienTuteurDto {
            etablissement: ecole,
            eleve: format!("{} {}", fiche.eleve_prenom, fiche.eleve_nom),
            organisme: fiche.organisme.unwrap_or_default(),
            du: d.du,
            au: d.au,
            referent: referent.as_ref().map(|(n, p, _)| {
                format!("{} {n}", p.clone().unwrap_or_default())
                    .trim()
                    .to_string()
            }),
            referent_email: referent.and_then(|r| r.2),
            mes_signalements: mes,
            evaluation: eval,
        })
    }

    pub async fn lien_tuteur_signaler(
        &self,
        etab: Uuid,
        jeton: &str,
        b: SignalerStageBody,
    ) -> R<()> {
        let (stage, d) = self.resoudre_lien_tuteur(etab, jeton).await?;
        if !["presence_ok", "absence", "retard", "incident"].contains(&b.type_signalement.as_str())
        {
            return Err(refus(RefusMetier::Invalide, "type de signalement inconnu"));
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let cree = inscrire(
            &mut tx,
            etab,
            stage,
            &d,
            &b.type_signalement,
            "tuteur",
            None,
            b.jour,
            b.heure,
            b.motif.as_deref(),
        )
        .await?;
        fin(tx).await?;
        if let Some((_, jour)) = cree {
            self.prevenir_signalement(etab, stage, &b.type_signalement, jour)
                .await;
        }
        Ok(())
    }

    /// Le tuteur propose ; il peut corriger tant que le référent n'a pas validé.
    pub async fn lien_tuteur_evaluer(&self, etab: Uuid, jeton: &str, b: EvaluerStageBody) -> R<()> {
        let (stage, d) = self.resoudre_lien_tuteur(etab, jeton).await?;
        let commentaire = texte(
            b.commentaire.as_deref(),
            2000,
            "le commentaire est trop long",
        )?;
        let mut tx = tenant(self.pool(), etab).await?;
        let e: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT id, etat FROM ent_stage_evaluation WHERE etablissement_id = $1 AND stage_id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(stage)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (id, etat) = e.ok_or_else(introuvable)?;
        if etat == "validee" {
            return Err(refus(
                RefusMetier::Conflit,
                "l'évaluation est déjà validée par l'établissement",
            ));
        }
        let jour = jour_etab(&mut tx, etab).await?;
        if b.niveaux.is_empty() {
            return Err(refus(
                RefusMetier::Invalide,
                "positionnez au moins une compétence",
            ));
        }
        sqlx::query("UPDATE ent_stage_evaluation_ligne SET niveau_tuteur = NULL WHERE etablissement_id = $1 AND evaluation_id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        for n in &b.niveaux {
            let echelle =
                c2_echelle_de_l_element(&mut tx, etab, n.element_id, d.eleve_id, jour).await?;
            if !niveaux_de(&mut tx, &echelle)
                .await?
                .iter()
                .any(|x| x.code == n.niveau)
            {
                return Err(refus(RefusMetier::Invalide, "niveau inconnu"));
            }
            let r = sqlx::query(
                "UPDATE ent_stage_evaluation_ligne SET niveau_tuteur = $4
                  WHERE etablissement_id = $1 AND evaluation_id = $2 AND element_id = $3",
            )
            .bind(etab)
            .bind(id)
            .bind(n.element_id)
            .bind(&n.niveau)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
            if r.rows_affected() != 1 {
                return Err(refus(
                    RefusMetier::Invalide,
                    "cette compétence n'est pas demandée",
                ));
            }
        }
        sqlx::query(
            "UPDATE ent_stage_evaluation SET etat = 'proposee', commentaire_tuteur = $3, proposee_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(commentaire)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        evenement(
            &mut tx,
            etab,
            EV_EVALUATION_PROPOSEE,
            stage,
            Uuid::nil(),
            serde_json::json!({ "stage_id": stage }),
        )
        .await?;
        let fiche = charger(&mut tx, etab, stage).await?;
        fin(tx).await?;
        let eleve = format!("{} {}", fiche.eleve_prenom, fiche.eleve_nom);
        let ecole = self.nom_etablissement_document(etab).await?;
        for adresse in self.adresses_suivi(etab, &d, false, false).await? {
            self.courriel(
                &adresse,
                &format!("Stage de {eleve} : l'avis du tuteur est arrivé"),
                format!("Bonjour,\n\nLe tuteur de {eleve} a rempli l'évaluation. À relire et valider dans l'ENT, rubrique Stages.\n\n{ecole}\n"),
                Vec::new(),
            )
            .await;
        }
        Ok(())
    }

    // ───────────────────────── Référent et établissement ─────────────────────────

    pub async fn suivi_stage_for_actor(&self, a: &Acteur<'_>, stage: Uuid) -> R<SuiviStageDto> {
        let (d, droits) = self.droits_suivi(a, stage).await?;
        if !droits.lire {
            return Err(EntDbError::Forbidden);
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let s = signalements(&mut tx, etab, stage, droits.valider, false).await?;
        let eval = evaluation(&mut tx, etab, stage, d.eleve_id, false).await?;
        let tuteur: Option<(String, String, Option<String>)> = sqlx::query_as(
            "SELECT nom, prenom, email FROM ent_entreprise_contact WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(d.tuteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let envoye: Option<(NaiveDate,)> = sqlx::query_as(
            "SELECT envoye_le::date FROM ent_stage_lien_tuteur
              WHERE etablissement_id = $1 AND stage_id = $2 AND revoque_le IS NULL AND envoye_le IS NOT NULL
                AND expire_le > now() AND contact_id = $3",
        )
        .bind(etab)
        .bind(stage)
        .bind(d.tuteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let fiche = charger_fiche(&mut tx, etab, stage).await?;
        fin(tx).await?;
        Ok(SuiviStageDto {
            eleve: fiche.0,
            organisme: fiche.1,
            du: d.du,
            au: d.au,
            etat: d.etat.clone(),
            signalements: s,
            evaluation: eval,
            lien_envoye_le: envoye.map(|e| e.0),
            tuteur_nom: tuteur.as_ref().map(|(n, p, _)| format!("{p} {n}")),
            tuteur_email: tuteur.and_then(|t| t.2),
            peut_suivre: droits.suivre,
            peut_valider: droits.valider,
        })
    }

    /// Mes stagiaires (référent), ou tous les stages suivis pour qui lit les stages de l'établissement.
    pub async fn stages_suivis_for_actor(&self, a: &Acteur<'_>) -> R<Vec<StageSuiviDto>> {
        let etab = a.etablissement_id;
        let tout = self
            .peut_lire_stages_etablissement(etab, a.user_id, a.role)
            .await?
            || self
                .a_action_etablissement(etab, a.user_id, a.role, Action::StagesPreparer)
                .await?;
        let direction = self
            .a_action_etablissement(etab, a.user_id, a.role, Action::StagesParametrer)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let moi = personne_de(&mut tx, etab, a.user_id).await?;
        let l = sqlx::query(
            "SELECT s.id, e.prenom || ' ' || e.nom AS eleve, COALESCE(o.raison_sociale, '') AS organisme,
                    s.du, s.au, s.etat, v.etat AS evaluation,
                    (SELECT count(*) FROM ent_stage_signalement g
                      WHERE g.etablissement_id = s.etablissement_id AND g.stage_id = s.id AND g.etat = 'a_traiter'
                        AND (g.type <> 'protege' OR $3 OR ($2::uuid IS NOT NULL AND s.referent_personne_id = $2))) AS a_traiter
               FROM ent_stage s
               JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id
               LEFT JOIN ent_entreprise o ON o.etablissement_id = s.etablissement_id AND o.id = s.entreprise_id
               LEFT JOIN ent_stage_evaluation v ON v.etablissement_id = s.etablissement_id AND v.stage_id = s.id
              WHERE s.etablissement_id = $1 AND s.etat IN ('signe', 'en_cours', 'interrompu', 'rompu', 'termine', 'evalue')
                AND ($4 OR ($2::uuid IS NOT NULL AND s.referent_personne_id = $2))
              ORDER BY a_traiter DESC, s.du, e.nom LIMIT 500",
        )
        .bind(etab)
        .bind(moi)
        .bind(direction)
        .bind(tout)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        Ok(l.iter()
            .map(|r| StageSuiviDto {
                stage_id: r.get("id"),
                eleve: r.get("eleve"),
                organisme: r.get("organisme"),
                du: r.get("du"),
                au: r.get("au"),
                etat: r.get("etat"),
                a_traiter: u32::try_from(r.get::<i64, _>("a_traiter")).unwrap_or(u32::MAX),
                evaluation: r.get("evaluation"),
            })
            .collect())
    }

    pub async fn traiter_signalement_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        signalement: Uuid,
        b: TraiterSignalementStageBody,
    ) -> R<()> {
        let (_, droits) = self.droits_suivi(a, stage).await?;
        if !droits.suivre && !droits.valider {
            return Err(EntDbError::Forbidden);
        }
        let note = texte(Some(&b.note), 1000, "la note est trop longue")?
            .ok_or_else(|| refus(RefusMetier::Invalide, "dites ce qui a été fait"))?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let r = sqlx::query(
            "UPDATE ent_stage_signalement SET etat = 'traite', traite_le = now(), traite_par = $4, traite_note = $5
              WHERE etablissement_id = $1 AND stage_id = $2 AND id = $3 AND etat = 'a_traiter'
                AND ($6 OR type <> 'protege')",
        )
        .bind(etab)
        .bind(stage)
        .bind(signalement)
        .bind(a.user_id)
        .bind(note)
        .bind(droits.valider)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        if r.rows_affected() != 1 {
            return Err(introuvable());
        }
        fin(tx).await?;
        Ok(())
    }

    /// Les compétences publiées parmi lesquelles le référent choisit : diplômes d'abord.
    pub async fn competences_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
    ) -> R<Vec<ReferentielStageDto>> {
        let (_, droits) = self.droits_suivi(a, stage).await?;
        if !droits.suivre {
            return Err(EntDbError::Forbidden);
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let l: Vec<(Uuid, String, bool, Uuid, String, String)> = sqlx::query_as(
            "SELECT r.id, r.libelle, r.origine = 'diplome', c.id, c.code, c.libelle_officiel
               FROM cmp_referentiel r
               JOIN cmp_referentiel_version v ON v.etablissement_id = r.etablissement_id AND v.referentiel_id = r.id AND v.etat = 'publiee'
               JOIN cmp_element c ON c.etablissement_id = v.etablissement_id AND c.version_id = v.id
              WHERE r.etablissement_id = $1 AND c.nature <> 'bloc' AND c.retire_le IS NULL
              ORDER BY r.origine <> 'diplome', r.libelle, r.id, c.ordre, c.code
              LIMIT 2000",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        let mut sortie: Vec<(Uuid, ReferentielStageDto)> = Vec::new();
        for (rid, libelle, diplome, id, code, l) in l {
            if sortie.last().is_none_or(|x| x.0 != rid) {
                sortie.push((
                    rid,
                    ReferentielStageDto {
                        libelle,
                        diplome,
                        elements: Vec::new(),
                    },
                ));
            }
            if let Some(x) = sortie.last_mut() {
                x.1.elements.push(ElementStageDto {
                    id,
                    code,
                    libelle: l,
                });
            }
        }
        Ok(sortie.into_iter().map(|x| x.1).collect())
    }

    /// Choisit les compétences et envoie au tuteur son lien.
    pub async fn demander_evaluation_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: DemanderEvaluationStageBody,
        base_url: &str,
    ) -> R<()> {
        let (d, droits) = self.droits_suivi(a, stage).await?;
        if !droits.suivre {
            return Err(EntDbError::Forbidden);
        }
        if !ETATS_SUIVI.contains(&d.etat.as_str()) || d.etat == "clos" {
            return Err(refus(
                RefusMetier::Conflit,
                "l'évaluation se demande une fois la convention signée",
            ));
        }
        let mut elements = b.elements.clone();
        let mut vus = std::collections::HashSet::new();
        elements.retain(|e| vus.insert(*e));
        if elements.is_empty() || elements.len() > MAX_COMPETENCES {
            return Err(refus(
                RefusMetier::Invalide,
                "choisissez entre 1 et 60 compétences",
            ));
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        if abri_actif(&mut tx, etab, stage).await? {
            return Err(refus_abri());
        }
        let (bons,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM cmp_element c
               JOIN cmp_referentiel_version v ON v.etablissement_id = c.etablissement_id AND v.id = c.version_id
              WHERE c.etablissement_id = $1 AND c.id = ANY($2) AND c.nature <> 'bloc' AND c.retire_le IS NULL AND v.etat = 'publiee'",
        )
        .bind(etab)
        .bind(&elements)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        if usize::try_from(bons).unwrap_or(0) != elements.len() {
            return Err(refus(
                RefusMetier::Conflit,
                "une compétence choisie n'est plus publiée",
            ));
        }
        let (id, etat): (Uuid, String) = sqlx::query_as(
            "INSERT INTO ent_stage_evaluation (id, etablissement_id, stage_id, demandee_par)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (etablissement_id, stage_id) DO UPDATE SET demandee_le = now()
             RETURNING id, etat",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(stage)
        .bind(a.user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        if etat != "demandee" {
            return Err(refus(
                RefusMetier::Conflit,
                "le tuteur a déjà répondu : relisez et validez",
            ));
        }
        sqlx::query("DELETE FROM ent_stage_evaluation_ligne WHERE etablissement_id = $1 AND evaluation_id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        for (ordre, element) in elements.iter().enumerate() {
            sqlx::query(
                "INSERT INTO ent_stage_evaluation_ligne (etablissement_id, evaluation_id, element_id, ordre)
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(etab)
            .bind(id)
            .bind(element)
            .bind(i32::try_from(ordre).unwrap_or(0))
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        }
        let moi = personne_de(&mut tx, etab, a.user_id).await?;
        journaliser(
            &mut tx,
            etab,
            stage,
            "evaluation_demandee",
            None,
            None,
            None,
            moi,
        )
        .await?;
        fin(tx).await?;
        self.envoyer_lien_tuteur(etab, stage, Some(a.user_id), base_url)
            .await
            .map_err(|e| match e {
                // La demande est déjà enregistrée : le dire, pour ne pas la croire perdue.
                EntDbError::EnvoiImpossible => refus(
                    RefusMetier::Conflit,
                    "évaluation demandée, mais le courriel au tuteur n'est pas parti : renvoyez-lui le lien",
                ),
                e => e,
            })
    }

    /// La validation du référent écrit les positionnements (source `pfmp`). Sans avis du tuteur (parti, injoignable),
    /// le référent peut valider seul ce qu'il a constaté.
    pub async fn valider_evaluation_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: EvaluerStageBody,
    ) -> R<()> {
        let (d, droits) = self.droits_suivi(a, stage).await?;
        if !droits.valider {
            return Err(EntDbError::Forbidden);
        }
        let bilan = texte(b.commentaire.as_deref(), 2000, "le bilan est trop long")?;
        if b.niveaux.is_empty() {
            return Err(refus(
                RefusMetier::Invalide,
                "positionnez au moins une compétence",
            ));
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let e: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT id, etat FROM ent_stage_evaluation WHERE etablissement_id = $1 AND stage_id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(stage)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (id, etat) = e.ok_or_else(introuvable)?;
        if etat == "validee" {
            return Err(refus(
                RefusMetier::Conflit,
                "cette évaluation est déjà validée",
            ));
        }
        let aujourdhui = jour_etab(&mut tx, etab).await?;
        let date = d.au.map_or(aujourdhui, |au| au.min(aujourdhui));
        c2_exiger_periode_ouverte(&mut tx, etab, d.eleve_id, d.eleve_id, date).await?;
        let mut vus = std::collections::HashSet::new();
        for n in &b.niveaux {
            if !vus.insert(n.element_id) {
                return Err(refus(
                    RefusMetier::Invalide,
                    "une compétence est donnée deux fois",
                ));
            }
            let echelle =
                c2_echelle_de_l_element(&mut tx, etab, n.element_id, d.eleve_id, date).await?;
            let niveau: Option<(Uuid,)> = sqlx::query_as(
                "SELECT n.id FROM ref_cmp_echelle_niveau n JOIN ref_cmp_echelle e ON e.id = n.echelle_id
                  WHERE e.code = $1 AND n.code = $2",
            )
            .bind(&echelle)
            .bind(&n.niveau)
            .fetch_optional(&mut *tx)
            .await
            .map_err(ecriture)?;
            let (niveau_id,) =
                niveau.ok_or_else(|| refus(RefusMetier::Invalide, "niveau inconnu"))?;
            let positionnement = Uuid::new_v4();
            let r = sqlx::query(
                "UPDATE ent_stage_evaluation_ligne SET niveau_valide = $4, positionnement_id = $5
                  WHERE etablissement_id = $1 AND evaluation_id = $2 AND element_id = $3",
            )
            .bind(etab)
            .bind(id)
            .bind(n.element_id)
            .bind(&n.niveau)
            .bind(positionnement)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
            if r.rows_affected() != 1 {
                return Err(refus(
                    RefusMetier::Invalide,
                    "cette compétence n'est pas demandée",
                ));
            }
            sqlx::query(
                "INSERT INTO cmp_positionnement (id, etablissement_id, eleve_id, element_id, date_positionnement, niveau_id, statut, source, auteur_user_id)
                 VALUES ($1, $2, $3, $4, $5, $6, 'positionne', 'pfmp', $7)",
            )
            .bind(positionnement)
            .bind(etab)
            .bind(d.eleve_id)
            .bind(n.element_id)
            .bind(date)
            .bind(niveau_id)
            .bind(a.user_id)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
            c2_evenement(
                &mut tx,
                etab,
                types::POSITIONNEMENTS_SAISIS,
                positionnement,
                d.eleve_id,
                a.user_id,
            )
            .await?;
        }
        sqlx::query(
            "UPDATE ent_stage_evaluation SET etat = 'validee', bilan_referent = $3, validee_par = $4, validee_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(bilan)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        if d.etat == "termine" {
            sqlx::query("UPDATE ent_stage SET etat = 'evalue', version = version + 1 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(stage)
                .execute(&mut *tx)
                .await
                .map_err(ecriture)?;
        }
        let moi = personne_de(&mut tx, etab, a.user_id).await?;
        journaliser(
            &mut tx,
            etab,
            stage,
            "evaluation_validee",
            None,
            None,
            None,
            moi,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            EV_EVALUE,
            stage,
            a.user_id,
            serde_json::json!({ "stage_id": stage }),
        )
        .await?;
        fin(tx).await?;
        Ok(())
    }

    // ───────────────────────── Élève et responsables ─────────────────────────

    /// L'appelant est-il l'élève de ce stage, ou l'un de ses responsables ? Rend `(dossier, est_l_eleve)`.
    pub(crate) async fn mon_stage(&self, a: &Acteur<'_>, stage: Uuid) -> R<(Dossier, bool)> {
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let d = dossier(&mut tx, etab, stage).await?;
        let (eleve,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3)",
        )
        .bind(etab)
        .bind(d.eleve_id)
        .bind(a.user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        let mut responsable = false;
        if !eleve {
            if let Some(moi) = personne_de(&mut tx, etab, a.user_id).await? {
                let jour = jour_etab(&mut tx, etab).await?;
                let t = titulaires_destinataires(
                    &mut tx,
                    etab,
                    d.eleve_id,
                    jour,
                    vue_titulaires(CONVENTION_STAGE.code, None),
                )
                .await?;
                responsable = t.iter().any(|x| x.personne_id == Some(moi));
            }
        }
        fin(tx).await?;
        if !eleve && !responsable {
            return Err(introuvable());
        }
        Ok((d, eleve))
    }

    /// « J'ai un problème » (élève ou responsable) et signalement protégé (élève seul).
    pub async fn alerter_mon_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: SignalerStageBody,
    ) -> R<()> {
        let (d, eleve) = self.mon_stage(a, stage).await?;
        match b.type_signalement.as_str() {
            "aide" => {}
            "protege" if eleve => {}
            "protege" => return Err(EntDbError::Forbidden),
            _ => return Err(refus(RefusMetier::Invalide, "type de signalement inconnu")),
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let auteur = if eleve { "eleve" } else { "responsable" };
        let cree = inscrire(
            &mut tx,
            etab,
            stage,
            &d,
            &b.type_signalement,
            auteur,
            Some(a.user_id),
            None,
            None,
            b.motif.as_deref(),
        )
        .await?;
        // STG-330 : la coupure est acquise dans la même transaction que le signalement.
        if let Some((signalement, _)) = cree {
            if b.type_signalement == "protege" {
                mettre_a_l_abri_tx(&mut tx, etab, stage, None, Some(signalement)).await?;
            }
        }
        fin(tx).await?;
        if let Some((_, jour)) = cree {
            self.prevenir_signalement(etab, stage, &b.type_signalement, jour)
                .await;
        }
        Ok(())
    }
}

impl PgEnt {
    /// Le calendrier fait avancer les stages signés : « en cours » au premier jour, « terminé » après le dernier,
    /// « évalué » si l'évaluation a été validée avant la fin. Un stage interrompu, rompu ou annulé ne bouge pas.
    pub async fn avancer_etats_stages_tache(&self) -> R<u64> {
        let etabs: Vec<(Uuid,)> = crate::tenant_tx::lire_par_etablissement(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("stages_avancement"),
            "SELECT DISTINCT etablissement_id FROM ent_stage WHERE etat IN ('signe', 'en_cours', 'termine')",
        )
        .await
        .map_err(ecriture)?;
        let borne = crate::service::etablissements_du_test();
        let mut total = 0;
        for (etab,) in etabs {
            if borne.as_ref().is_some_and(|b| !b.contains(&etab)) {
                continue;
            }
            // Un établissement en échec n'arrête pas les autres : il sera repris au passage suivant.
            match self.avancer_etats_stages_etab(etab).await {
                Ok(n) => total += n,
                Err(e) => tracing::warn!(%etab, "avancement des stages : {e}"),
            }
        }
        total += self.relancer_periodes_stage_tache().await?;
        Ok(total)
    }

    async fn avancer_etats_stages_etab(&self, etab: Uuid) -> R<u64> {
        let mut total = 0;
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        for sql in [
            "UPDATE ent_stage SET etat = 'en_cours', version = version + 1
              WHERE etablissement_id = $1 AND etat = 'signe' AND du <= $2 AND au >= $2",
            "UPDATE ent_stage SET etat = 'termine', version = version + 1
              WHERE etablissement_id = $1 AND etat IN ('signe', 'en_cours') AND au < $2",
            "UPDATE ent_stage s SET etat = 'evalue', version = s.version + 1
              WHERE s.etablissement_id = $1 AND s.etat = 'termine' AND s.au < $2
                AND EXISTS (SELECT 1 FROM ent_stage_evaluation v
                             WHERE v.etablissement_id = s.etablissement_id AND v.stage_id = s.id
                               AND v.etat = 'validee')",
        ] {
            total += sqlx::query(sql)
                .bind(etab)
                .bind(jour)
                .execute(&mut *tx)
                .await
                .map_err(ecriture)?
                .rows_affected();
        }
        fin(tx).await?;
        Ok(total)
    }
}
