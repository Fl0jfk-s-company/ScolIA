//! Messagerie, lot M7a (`docs/socles/16_MESSAGERIE.md` §18, §19.6 ; R-M35, R-M36 ; Q-M16 ; CM-63 ; MSG-117, MSG-120,
//! MSG-143, MSG-144, MSG-240, MSG-241, MSG-243) : le carnet de correspondance comme fil de la messagerie.
//!
//! * Un **mot** est un message (`type = 'mot'`) d'un fil de nature `carnet`, **un par élève et par foyer** : jamais lu
//!   de l'autre foyer. L'élève majeur a son propre fil (D23), jamais lu de ses parents.
//! * L'écriture exige le droit effectif `suivi.eleve` **sur cet élève** (D7, D-022) et `messagerie.eleve` ; la remise suit
//!   la plage calme comme tout message d'un personnel (D24).
//! * **Prise de connaissance signée** : un titulaire avec autorité parentale (lien communicant, non interdit) ou l'élève
//!   **majeur** ; jamais un mineur (R-M35). Un seul titulaire suffit sauf mot « les deux » (Q-M16). La preuve porte la
//!   version et l'empreinte du texte signé ; un mot signé ne se corrige plus. Ajout seul.
//! * R-M36 : une observation reste dans le carnet ; ce module n'écrit rien dans la discipline.
//! * Les avis sont ceux du gabarit neutre (R-M16) : jamais le type, le texte ni l'élève.
//!
//! Hors de ce lot (M7b) : reprise de l'ancien carnet (MIG-5), mot écrit par la famille (`mot_famille`), mot en lot,
//! relance de signature par le socle 8, cartes d'action.

#![allow(clippy::too_many_arguments, clippy::type_complexity)]

use chrono::{DateTime, Utc};
use domain_eleve::{DomainError, OuvrirFil, MSG_CORPS_MAX_CARACTERES};
use ent_auth::{Action, Role};
use ent_events::{types, AggregateKind, MetierEventDraft};
use serde::Serialize;
use serde_json::json;
use sqlx::FromRow;
use uuid::Uuid;

use crate::msg_repo::PorteeFil;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const SUJET_CARNET: &str = "Carnet de correspondance";

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::MsgFilIntrouvable)
}

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

/// Le fil carnet qui reçoit un nouveau mot, **verrouillé** jusqu'à la fin de la transaction : le fil ouvert de cette
/// portée. Aucun fil, ou seulement des fils clos : `None` (un nouveau fil est créé ; un fil clos garde sa date de clôture
/// et sa durée de conservation). Un fil gelé sans fil ouvert à côté : refus, le gel n'est jamais contourné. Le texte du
/// refus ne nomme pas le gel.
async fn fil_carnet_a_ecrire(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    eleve: Uuid,
    portee: &PorteeFil,
) -> Result<Option<Uuid>, EntDbError> {
    let fil: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT id, etat FROM ent_msg_fil
          WHERE etablissement_id = $1 AND eleve_id = $2 AND nature = 'carnet' AND audience = $3
            AND foyer_lecteur_id IS NOT DISTINCT FROM $4 AND prive_user_id IS NOT DISTINCT FROM $5
            AND etat <> 'clos'
          ORDER BY (etat = 'gele'), created_at LIMIT 1
          FOR UPDATE",
    )
    .bind(etab)
    .bind(eleve)
    .bind(portee.audience)
    .bind(portee.foyer_lecteur_id)
    .bind(portee.prive_user_id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    match fil {
        Some((_, etat)) if etat == "gele" => Err(EntDbError::ConflitDossier(
            "ce carnet ne reçoit pas de nouveau mot pour le moment : voyez avec la direction de l'établissement",
        )),
        autre => Ok(autre.map(|(id, _)| id)),
    }
}

/// Types qu'un personnel peut écrire (§18). `mot_famille` viendra avec M7b.
pub const TYPES_MOT_PERSONNEL: &[&str] = &[
    "information",
    "observation",
    "oubli",
    "retard",
    "demande_rdv",
    "autorisation",
];

/// Un mot à écrire.
#[derive(Debug, Clone)]
pub struct EcrireMot {
    pub etablissement_id: Uuid,
    pub eleve_id: Uuid,
    pub actor_user_id: Uuid,
    pub type_mot: String,
    /// `comportement` ou `travail`, pour une observation et seulement elle.
    pub categorie: Option<String>,
    pub corps: String,
    pub signature_requise: bool,
    /// Q-M16 : tous les titulaires doivent signer.
    pub signature_des_deux: bool,
    /// §18 : l'élève ne le voit pas.
    pub responsables_seulement: bool,
}

/// Nombre d'élèves d'un envoi à une classe ou un groupe.
pub const MOT_CLASSE_MAX: usize = 200;

/// Bilan d'un mot de classe : les élèves pour qui il est parti, ceux pour qui il n'a pas pu l'être.
#[derive(Debug, Clone, Default, Serialize)]
pub struct MotDeClasse {
    pub ecrits: Vec<Uuid>,
    pub non_ecrits: Vec<Uuid>,
}

/// Un mot écrit, dans l'un des fils (un par foyer).
#[derive(Debug, Clone, Serialize)]
pub struct MotEcrit {
    pub fil_id: Uuid,
    pub message_id: Uuid,
    pub remise_prevue_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SignatureVue {
    pub signataire_user_id: Uuid,
    pub qualite: String,
    pub signe_le: DateTime<Utc>,
}

/// Un mot du carnet **tel que ce compte le voit**.
#[derive(Debug, Clone, Serialize)]
pub struct MotVue {
    pub message_id: Uuid,
    pub fil_id: Uuid,
    pub eleve_id: Uuid,
    pub type_mot: String,
    pub categorie: Option<String>,
    /// `mot_famille` : retard, absence, demande ou information.
    pub objet: Option<String>,
    pub corps: String,
    pub auteur_user_id: Uuid,
    pub cree_le: DateTime<Utc>,
    pub signature_requise: bool,
    pub signature_des_deux: bool,
    pub responsables_seulement: bool,
    /// Signature demandée et complète.
    pub signature_complete: bool,
    /// Ce compte a déjà signé.
    pub signe_par_moi: bool,
    /// Personnel seulement : qui a signé et quand. Absent côté famille et élève.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signatures: Option<Vec<SignatureVue>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SignatureMot {
    pub message_id: Uuid,
    pub qualite: String,
    pub version_signee: i32,
    pub signe_le: DateTime<Utc>,
    pub signature_complete: bool,
}

/// MSG-243 : un mot dont la signature manque.
#[derive(Debug, Clone, Serialize, FromRow)]
pub struct MotASigner {
    pub message_id: Uuid,
    pub fil_id: Uuid,
    pub eleve_id: Uuid,
    pub type_mot: String,
    pub cree_le: DateTime<Utc>,
    pub signatures_recues: i64,
    pub signatures_attendues: i64,
}

/// Validation pure d'un mot (avant toute écriture).
pub fn valider_mot(cmd: &EcrireMot) -> Result<String, DomainError> {
    let corps = cmd.corps.trim().to_string();
    if corps.is_empty() {
        return Err(DomainError::MessageVide);
    }
    if corps.chars().count() > MSG_CORPS_MAX_CARACTERES {
        return Err(DomainError::MessageTropLong);
    }
    if !TYPES_MOT_PERSONNEL.contains(&cmd.type_mot.as_str()) {
        return Err(DomainError::MessageVide);
    }
    let observation = cmd.type_mot == "observation";
    let categorie_ok = match cmd.categorie.as_deref() {
        Some("comportement" | "travail") => observation,
        None => !observation,
        Some(_) => false,
    };
    if !categorie_ok || (cmd.signature_des_deux && !cmd.signature_requise) {
        return Err(DomainError::MessageVide);
    }
    Ok(corps)
}

/// Combien de signatures complètent un mot : `$1` = établissement, `$2` = mot. Un titulaire suffit, sauf « les deux » :
/// tous les titulaires (autorité parentale, lien communicant, messagerie ouverte : les autres ne lisent pas le mot)
/// participants du fil ; l'élève majeur : lui seul.
const SQL_ATTENDUES: &str = "CASE WHEN mo.signature_des_deux THEN GREATEST(1, (
        SELECT count(DISTINCT l.user_id) FROM ent_msg_participant p
          JOIN ent_personne pe ON pe.etablissement_id = p.etablissement_id AND pe.id = p.personne_id
          JOIN ent_eleve_lien_communicant l ON l.etablissement_id = p.etablissement_id
                                           AND l.user_id = pe.user_id AND l.eleve_id = mo.eleve_id
                                           AND l.autorite_parentale
          JOIN ent_eleve_lien_messagerie o ON o.etablissement_id = l.etablissement_id AND o.id = l.id
         WHERE p.etablissement_id = mo.etablissement_id AND p.fil_id = mo.fil_id
           AND p.cote = 'famille' AND p.au IS NULL))
     ELSE 1 END";

#[derive(FromRow)]
struct LigneMot {
    message_id: Uuid,
    fil_id: Uuid,
    eleve_id: Uuid,
    type_mot: String,
    categorie: Option<String>,
    objet: Option<String>,
    signature_requise: bool,
    signature_des_deux: bool,
    responsables_seulement: bool,
    nb_signatures: i64,
    attendues: i64,
    signe_par_moi: bool,
}

impl PgEnt {
    /// MSG-241, MSG-143, MSG-144 : écrire un mot au carnet. Un mot par foyer de l'élève (jumeaux, R-M3), ou un seul pour
    /// l'élève majeur. Retourne un [`MotEcrit`] par fil.
    pub async fn ecrire_mot_for_actor(
        &self,
        role: &str,
        cmd: EcrireMot,
    ) -> Result<Vec<MotEcrit>, EntDbError> {
        self.ecrire_mot_a(role, cmd, Utc::now()).await
    }

    /// EQ097 : le même mot pour une classe ou un groupe, un mot par élève, chacun avec sa signature. Les droits,
    /// le gel et l'envoi sont ceux du mot unitaire, élève par élève ; ce qui est refusé pour l'un est dit à
    /// l'auteur et n'arrête pas les autres. Le texte, vérifié avant tout envoi, ne part à personne s'il est refusé.
    pub async fn ecrire_mot_classe_for_actor(
        &self,
        role: &str,
        modele: EcrireMot,
        eleves: &[Uuid],
    ) -> Result<MotDeClasse, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let mut uniques = eleves.to_vec();
        uniques.sort_unstable();
        uniques.dedup();
        if uniques.is_empty() || uniques.len() > MOT_CLASSE_MAX {
            return Err(EntDbError::SaisieInvalide("choisissez de 1 à 200 élèves"));
        }
        valider_mot(&modele)?;
        let mut bilan = MotDeClasse::default();
        for eleve_id in uniques {
            let cmd = EcrireMot {
                eleve_id,
                ..modele.clone()
            };
            match self.ecrire_mot_for_actor(role, cmd).await {
                Ok(_) => bilan.ecrits.push(eleve_id),
                Err(e) => {
                    tracing::warn!(erreur = %e, "mot de classe non écrit pour un élève");
                    bilan.non_ecrits.push(eleve_id);
                }
            }
        }
        Ok(bilan)
    }

    pub(crate) async fn ecrire_mot_a(
        &self,
        role: &str,
        cmd: EcrireMot,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<MotEcrit>, EntDbError> {
        let etab = cmd.etablissement_id;
        let user = cmd.actor_user_id;
        // D7, D9 : personnel seulement, droit effectif sur CET élève, et l'élève n'est pas caché à ce personnel.
        if !Role::parse(role).is_some_and(|r| r.is_staff())
            || !self
                .autoriser_eleve(etab, user, role, Action::SuiviEleve, cmd.eleve_id)
                .await?
            || !self
                .actor_can_access_msg_fil(etab, user, role, cmd.eleve_id)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.eleves
            .get(etab, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let corps = valider_mot(&cmd)?;
        let portees = self
            .portees_ouverture(
                role,
                &OuvrirFil {
                    etablissement_id: etab,
                    eleve_id: cmd.eleve_id,
                    sujet: SUJET_CARNET.into(),
                    premier_message: corps.clone(),
                    actor_user_id: user,
                },
            )
            .await?;
        let (remise, _) = self
            .remise_et_derogation(etab, user, role, None, maintenant, None)
            .await?;
        let portees: Vec<PorteeFil> = portees
            .into_iter()
            .map(|p| PorteeFil {
                vie_scolaire: true,
                ..p
            })
            .collect();
        // Un carnet par foyer : aucun mot n'est écrit si l'un d'eux est gelé (pas d'envoi à un seul foyer).
        {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            for portee in &portees {
                fil_carnet_a_ecrire(&mut tx, etab, cmd.eleve_id, portee).await?;
            }
        }
        let mut ecrits = Vec::with_capacity(portees.len());
        for portee in portees {
            let (fil_id, message_id) = self
                .poser_mot(&cmd, &corps, portee, remise, "personnel", None)
                .await?;
            self.events
                .publish(MetierEventDraft {
                    etablissement_id: etab,
                    type_name: types::MESSAGERIE_MOT_CREE.to_string(),
                    aggregate: AggregateKind::MsgFil,
                    aggregate_id: fil_id,
                    eleve_id: Some(cmd.eleve_id),
                    // Ni le texte ni le type : l'événement est immuable (D4).
                    payload: json!({ "message_id": message_id, "signature_requise": cmd.signature_requise }),
                    actor_user_id: Some(user.to_string()),
                })
                .await?;
            if let Some(fil) = self.messages.get_fil(etab, fil_id).await? {
                self.avertir_famille_message(
                    &fil,
                    message_id,
                    "carnet",
                    "Nouveau mot au carnet de correspondance — ouvrez le portail famille.",
                    remise,
                    user,
                )
                .await;
            }
            ecrits.push(MotEcrit {
                fil_id,
                message_id,
                remise_prevue_le: remise,
            });
        }
        Ok(ecrits)
    }

    /// Fil `carnet` (créé au besoin), message `mot` et ligne de mot : **une transaction**.
    async fn poser_mot(
        &self,
        cmd: &EcrireMot,
        corps: &str,
        portee: PorteeFil,
        remise: Option<DateTime<Utc>>,
        origine: &str,
        objet: Option<&str>,
    ) -> Result<(Uuid, Uuid), EntDbError> {
        let etab = cmd.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existant = fil_carnet_a_ecrire(&mut tx, etab, cmd.eleve_id, &portee).await?;
        let fil_id = match existant {
            Some(id) => id,
            None => {
                let id = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO ent_msg_fil (id, etablissement_id, eleve_id, sujet, created_by_user_id, created_at,
                        last_message_at, archive, priorite, prive_user_id, foyer_id, audience, vie_scolaire,
                        foyer_lecteur_id)
                     VALUES ($1,$2,$3,$4,$5,clock_timestamp(),clock_timestamp(),false,'normale',$6,$7,$8,true,$9)",
                )
                .bind(id)
                .bind(etab)
                .bind(cmd.eleve_id)
                .bind(SUJET_CARNET)
                .bind(cmd.actor_user_id)
                .bind(portee.prive_user_id)
                .bind(portee.foyer_id)
                .bind(portee.audience)
                .bind(portee.foyer_lecteur_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                sqlx::query(
                    "UPDATE ent_msg_fil f SET nature = 'carnet', origine = $3,
                            ouvert_par_personne_id = (SELECT pe.id FROM ent_personne pe
                                WHERE pe.etablissement_id = f.etablissement_id AND pe.user_id = f.created_by_user_id
                                  AND pe.fusionnee_dans IS NULL),
                            reprise_m1_le = now()
                      WHERE f.etablissement_id = $1 AND f.id = $2",
                )
                .bind(etab)
                .bind(id)
                .bind(origine)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                sqlx::query(
                    "INSERT INTO ent_msg_fil_eleve (etablissement_id, fil_id, eleve_id) VALUES ($1,$2,$3)
                     ON CONFLICT DO NOTHING",
                )
                .bind(etab)
                .bind(id)
                .bind(cmd.eleve_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                sqlx::query("SELECT ent_msg_peupler_famille($1)")
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                sqlx::query("SELECT ent_msg_ajouter_participant($1, $2, 'auteur', 'auteur')")
                    .bind(id)
                    .bind(cmd.actor_user_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                id
            }
        };
        let message_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_msg (id, etablissement_id, fil_id, auteur_user_id, corps, created_at, type,
                                  remise_prevue_le)
             VALUES ($1,$2,$3,$4,$5,clock_timestamp(),'mot',$6)",
        )
        .bind(message_id)
        .bind(etab)
        .bind(fil_id)
        .bind(cmd.actor_user_id)
        .bind(corps)
        .bind(remise)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("SELECT ent_msg_ajouter_participant($1, $2, 'ajoute', 'a_ecrit')")
            .bind(fil_id)
            .bind(cmd.actor_user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query(
            "UPDATE ent_msg m SET auteur_personne_id = pe.id FROM ent_personne pe
              WHERE m.etablissement_id = $1 AND m.id = $2 AND pe.etablissement_id = m.etablissement_id
                AND pe.user_id = m.auteur_user_id AND pe.fusionnee_dans IS NULL",
        )
        .bind(etab)
        .bind(message_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_msg_fil SET last_message_at = clock_timestamp(), archive = false
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(fil_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_msg_mot (etablissement_id, message_id, fil_id, eleve_id, type, categorie,
                signature_requise, signature_des_deux, responsables_seulement, auteur_user_id, objet)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        )
        .bind(etab)
        .bind(message_id)
        .bind(fil_id)
        .bind(cmd.eleve_id)
        .bind(&cmd.type_mot)
        .bind(cmd.categorie.as_deref())
        .bind(cmd.signature_requise)
        .bind(cmd.signature_des_deux)
        .bind(cmd.responsables_seulement)
        .bind(cmd.actor_user_id)
        .bind(objet)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok((fil_id, message_id))
    }

    /// MSG-120 (famille) et MSG-240 (personnel) : le carnet d'un élève **tel que ce compte le voit**. Les fils passent
    /// par le contrôle de lecture unique (R-M2) : un parent ne lit que son foyer, jamais s'il est visé par une
    /// interdiction de communication ; l'élève ne lit ni les mots « aux responsables seulement » ni le carnet de ses parents.
    pub async fn carnet_de_l_eleve_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<MotVue>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !self
            .actor_can_access_msg_fil(etab, user, role, eleve_id)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let ids: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_msg_fil WHERE etablissement_id = $1 AND eleve_id = $2 AND nature = 'carnet'
              ORDER BY created_at",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = ids.into_iter().map(|(i,)| i).collect();
        let fils = self.messages.get_fils_lot(etab, &ids).await?;
        let lisibles = self
            .actor_can_access_fils_lot(etab, user, role, &fils)
            .await?;
        let est_personnel = parsed.is_staff();
        let mut vues: Vec<MotVue> = Vec::new();
        for fil in fils.iter().filter(|f| lisibles.contains(&f.id)) {
            // `list_messages` applique remise différée et retraits ; le mot n'est lu que par cette voie.
            let messages = self.messages.list_messages(etab, fil.id, user).await?;
            if messages.is_empty() {
                continue;
            }
            let mids: Vec<Uuid> = messages.iter().map(|m| m.id).collect();
            let lignes: Vec<LigneMot> = sqlx::query_as(&format!(
                "SELECT mo.message_id, mo.fil_id, mo.eleve_id, mo.type AS type_mot, mo.categorie, mo.objet,
                        mo.signature_requise, mo.signature_des_deux, mo.responsables_seulement,
                        (SELECT count(*) FROM ent_msg_mot_signature s
                          WHERE s.etablissement_id = mo.etablissement_id AND s.message_id = mo.message_id) AS nb_signatures,
                        ({SQL_ATTENDUES})::bigint AS attendues,
                        EXISTS (SELECT 1 FROM ent_msg_mot_signature s
                                 WHERE s.etablissement_id = mo.etablissement_id AND s.message_id = mo.message_id
                                   AND s.signataire_user_id = $3) AS signe_par_moi
                   FROM ent_msg_mot mo
                  WHERE mo.etablissement_id = $1 AND mo.message_id = ANY($2)"
            ))
            .bind(etab)
            .bind(&mids)
            .bind(user)
            .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
            .await
            .map_err(db)?;
            for l in lignes {
                if parsed == Role::Eleve && l.responsables_seulement {
                    continue;
                }
                let Some(m) = messages.iter().find(|m| m.id == l.message_id) else {
                    continue;
                };
                let signatures = if est_personnel {
                    let rows: Vec<(Uuid, String, DateTime<Utc>)> = sqlx::query_as(
                        "SELECT signataire_user_id, qualite, signe_le FROM ent_msg_mot_signature
                          WHERE etablissement_id = $1 AND message_id = $2 ORDER BY signe_le",
                    )
                    .bind(etab)
                    .bind(l.message_id)
                    .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
                    .await
                    .map_err(db)?;
                    Some(
                        rows.into_iter()
                            .map(|(u, q, t)| SignatureVue {
                                signataire_user_id: u,
                                qualite: q,
                                signe_le: t,
                            })
                            .collect(),
                    )
                } else {
                    None
                };
                vues.push(MotVue {
                    message_id: l.message_id,
                    fil_id: l.fil_id,
                    eleve_id: l.eleve_id,
                    type_mot: l.type_mot,
                    categorie: l.categorie,
                    objet: l.objet,
                    corps: m.corps.clone(),
                    auteur_user_id: m.auteur_user_id,
                    cree_le: m.created_at,
                    signature_requise: l.signature_requise,
                    signature_des_deux: l.signature_des_deux,
                    responsables_seulement: l.responsables_seulement,
                    signature_complete: l.signature_requise && l.nb_signatures >= l.attendues,
                    signe_par_moi: l.signe_par_moi,
                    signatures,
                });
            }
        }
        vues.sort_by_key(|v| (std::cmp::Reverse(v.cree_le), v.message_id));
        Ok(vues)
    }

    /// MSG-121 : la famille écrit un mot au carnet (retard prévu, absence, demande, information). Titulaire avec autorité
    /// parentale et droit « vie scolaire », lien communicant (interdiction relue). Le mot va dans le fil carnet **de son
    /// foyer** ; les personnels qui suivent l'élève sont prévenus par l'avis neutre de la messagerie.
    pub async fn ecrire_mot_famille_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        eleve_id: Uuid,
        objet: &str,
        corps: &str,
    ) -> Result<MotEcrit, EntDbError> {
        if Role::parse(role) != Some(Role::Parent) {
            return Err(EntDbError::Forbidden);
        }
        let Some((lien, autorite)) = self.foyers.lien_communicant(etab, user, eleve_id).await?
        else {
            return Err(EntDbError::Forbidden);
        };
        if !autorite || !lien.peut_voir_vs {
            return Err(EntDbError::Forbidden);
        }
        // Le carnet est dans la messagerie : fermée, le parent ne lirait ni son mot ni la réponse.
        if !self
            .foyers
            .rubrique_ouverte(etab, user, eleve_id, "messagerie")
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        if !["retard", "absence", "demande", "information"].contains(&objet) {
            return Err(DomainError::MessageVide.into());
        }
        let corps = corps.trim().to_string();
        if corps.is_empty() {
            return Err(DomainError::MessageVide.into());
        }
        if corps.chars().count() > MSG_CORPS_MAX_CARACTERES {
            return Err(DomainError::MessageTropLong.into());
        }
        let portee = PorteeFil {
            vie_scolaire: true,
            foyer_lecteur_id: lien.foyer_id,
            prive_user_id: if lien.foyer_id.is_none() {
                Some(user)
            } else {
                None
            },
            ..PorteeFil::responsables()
        };
        let cmd = EcrireMot {
            etablissement_id: etab,
            eleve_id,
            actor_user_id: user,
            type_mot: "mot_famille".into(),
            categorie: None,
            corps: corps.clone(),
            signature_requise: false,
            signature_des_deux: false,
            responsables_seulement: false,
        };
        let (fil_id, message_id) = self
            .poser_mot(&cmd, &corps, portee, None, "famille", Some(objet))
            .await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: etab,
                type_name: types::MESSAGERIE_MOT_CREE.to_string(),
                aggregate: AggregateKind::MsgFil,
                aggregate_id: fil_id,
                eleve_id: Some(eleve_id),
                payload: json!({ "message_id": message_id, "signature_requise": false }),
                actor_user_id: Some(user.to_string()),
            })
            .await?;
        if let Some(fil) = self.messages.get_fil(etab, fil_id).await? {
            let msg = domain_eleve::Message {
                id: message_id,
                etablissement_id: etab,
                fil_id,
                auteur_user_id: user,
                corps,
                created_at: Utc::now(),
            };
            self.prevenir_personnels_famille(&fil, &msg, Utc::now())
                .await;
        }
        Ok(MotEcrit {
            fil_id,
            message_id,
            remise_prevue_le: None,
        })
    }

    /// MSG-117 : signer la prise de connaissance d'un mot.
    pub async fn signer_mot_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        message_id: Uuid,
    ) -> Result<SignatureMot, EntDbError> {
        let ligne: Option<(Uuid, Uuid, bool)> = sqlx::query_as(
            "SELECT fil_id, eleve_id, signature_requise FROM ent_msg_mot WHERE etablissement_id = $1 AND message_id = $2",
        )
        .bind(etab)
        .bind(message_id)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        let (fil_id, eleve_id, requise) = ligne.ok_or_else(introuvable)?;
        let fil = self
            .messages
            .get_fil(etab, fil_id)
            .await?
            .ok_or_else(introuvable)?;
        if !self.actor_can_access_fil(etab, user, role, &fil).await? {
            return Err(introuvable());
        }
        // Le mot doit être remis et non retiré : `list_messages` ne rend que ce que ce compte peut lire.
        if !self
            .messages
            .list_messages(etab, fil_id, user)
            .await?
            .iter()
            .any(|m| m.id == message_id)
        {
            return Err(introuvable());
        }
        let qualite = match Role::parse(role) {
            Some(Role::Parent) => {
                // R-M35 : titulaire avec autorité parentale, non visé par une interdiction de communication.
                let lien = self.foyers.lien_communicant(etab, user, eleve_id).await?;
                if !lien.is_some_and(|(_, autorite)| autorite) {
                    return Err(EntDbError::Forbidden);
                }
                "titulaire"
            }
            Some(Role::Eleve) => {
                // R-M35 : jamais un mineur ; l'élève majeur signe pour lui-même.
                let jour = self.aujourdhui_etablissement(etab).await?;
                let est_lui =
                    self.eleve_comptes.eleve_id_for_user(etab, user).await? == Some(eleve_id);
                if !est_lui || !self.eleve_est_majeur(etab, eleve_id, jour).await? {
                    return Err(EntDbError::Forbidden);
                }
                "eleve_majeur"
            }
            _ => return Err(EntDbError::Forbidden),
        };
        if !requise {
            return Err(EntDbError::ConflitDossier(
                "aucune signature n'est demandée pour ce mot",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(i32, DateTime<Utc>)> = sqlx::query_as(
            "INSERT INTO ent_msg_mot_signature (id, etablissement_id, message_id, signataire_user_id,
                    signataire_personne_id, qualite, version_signee, empreinte_signee)
             SELECT $1, m.etablissement_id, m.id, $3, ent_msg_personne_du_compte(m.etablissement_id, $3), $4,
                    m.version, encode(sha256(convert_to(m.corps, 'UTF8')), 'hex')
               FROM ent_msg m WHERE m.etablissement_id = $2 AND m.id = $5
             ON CONFLICT (etablissement_id, message_id, signataire_user_id) DO NOTHING
             RETURNING version_signee, signe_le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(user)
        .bind(qualite)
        .bind(message_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((version_signee, signe_le)) = r else {
            return Err(EntDbError::ConflitDossier("tu as déjà signé ce mot"));
        };
        let (recues, attendues): (i64, i64) = sqlx::query_as(&format!(
            "SELECT (SELECT count(*) FROM ent_msg_mot_signature s
                      WHERE s.etablissement_id = mo.etablissement_id AND s.message_id = mo.message_id),
                    ({SQL_ATTENDUES})::bigint
               FROM ent_msg_mot mo WHERE mo.etablissement_id = $1 AND mo.message_id = $2"
        ))
        .bind(etab)
        .bind(message_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: etab,
                type_name: types::MESSAGERIE_MOT_SIGNE.to_string(),
                aggregate: AggregateKind::MsgFil,
                aggregate_id: fil_id,
                eleve_id: Some(eleve_id),
                payload: json!({ "message_id": message_id, "qualite": qualite }),
                actor_user_id: Some(user.to_string()),
            })
            .await?;
        Ok(SignatureMot {
            message_id,
            qualite: qualite.to_string(),
            version_signee,
            signe_le,
            signature_complete: recues >= attendues,
        })
    }

    /// MSG-243 : les mots dont la signature manque. Personnel : ceux qu'il a écrits, ou, avec `eleve_id`, ceux d'un
    /// élève qu'il suit (PP, CPE : droit `suivi.eleve` sur cet élève).
    pub async fn mots_a_signer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        eleve_id: Option<Uuid>,
    ) -> Result<Vec<MotASigner>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        if let Some(e) = eleve_id {
            if !self
                .autoriser_eleve(etab, user, role, Action::SuiviEleve, e)
                .await?
                || !self.actor_can_access_msg_fil(etab, user, role, e).await?
            {
                return Err(EntDbError::Forbidden);
            }
        }
        let mut lignes: Vec<MotASigner> = sqlx::query_as(&format!(
            "SELECT * FROM (
                SELECT mo.message_id, mo.fil_id, mo.eleve_id, mo.type AS type_mot, m.created_at AS cree_le,
                       (SELECT count(*) FROM ent_msg_mot_signature s
                         WHERE s.etablissement_id = mo.etablissement_id AND s.message_id = mo.message_id) AS signatures_recues,
                       ({SQL_ATTENDUES})::bigint AS signatures_attendues
                  FROM ent_msg_mot mo
                  JOIN ent_msg m ON m.etablissement_id = mo.etablissement_id AND m.id = mo.message_id
                 WHERE mo.etablissement_id = $1 AND mo.signature_requise AND m.retire_le IS NULL
                   AND (m.remise_prevue_le IS NULL OR m.remise_prevue_le <= now())
                   AND (($2::uuid IS NULL AND mo.auteur_user_id = $3) OR mo.eleve_id = $2)
             ) t WHERE signatures_recues < signatures_attendues
             ORDER BY cree_le, message_id"
        ))
        .bind(etab)
        .bind(eleve_id)
        .bind(user)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        // Un personnel qui ne suit plus l'élève ne le voit plus : relu mot par élève (D-022).
        if eleve_id.is_none() {
            let mut gardes = Vec::with_capacity(lignes.len());
            for l in lignes.drain(..) {
                if self
                    .autoriser_eleve(etab, user, role, Action::SuiviEleve, l.eleve_id)
                    .await?
                {
                    gardes.push(l);
                }
            }
            lignes = gardes;
        }
        Ok(lignes)
    }
}
