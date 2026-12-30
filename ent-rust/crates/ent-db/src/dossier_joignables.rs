//! Socle 4, lot A11 (§8.12, ADM-60) : « qui recevra » un envoi et « appeler la famille » (`joignables`).
//!
//! Rien n'est montré au-delà de la fiche administrative : on part de `lecture_dossier_admin` (droits, conflit
//! d'intérêts, élève protégé). Les retenus d'un envoi sont ceux du port `dossier_destinataires`, jamais un second calcul.

use std::collections::{HashMap, HashSet};

use domain_eleve::residence::FoyerDuJour;
use ent_auth::{Groupe, Role};
use ent_types::dossier_destinataires::{
    ApercuDestinatairesDto, ContactOrdonneDto, DestinataireApercuDto, EcarteDto, JoignablesDto,
};

use super::*;
use crate::foyer_repo::DroitLien;

const MASQUE_PROTECTION: &str = "Non destinataire (voir la direction)";

/// Ce qui écarte un lien, lu en une fois.
#[derive(sqlx::FromRow)]
struct Etat {
    lien_id: Uuid,
    hors_dates: bool,
    interdit: bool,
    ne_pas_solliciter: bool,
    acces_ferme: bool,
}

async fn etats_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<HashMap<Uuid, Etat>, EntDbError> {
    let l: Vec<Etat> = sqlx::query_as(
        "SELECT l.id AS lien_id,
                NOT ((l.date_debut IS NULL OR l.date_debut <= ent_aujourdhui_etab(l.etablissement_id))
                 AND (l.date_fin IS NULL OR l.date_fin >= ent_aujourdhui_etab(l.etablissement_id))) AS hors_dates,
                EXISTS (SELECT 1 FROM ent_lien_interdictions(l.etablissement_id, l.eleve_id, l.id, l.personne_id,
                                                             l.created_at)) AS interdit,
                EXISTS (SELECT 1 FROM ent_personne_reserve r
                         WHERE r.etablissement_id = l.etablissement_id AND r.personne_id = l.personne_id
                           AND r.ne_pas_solliciter) AS ne_pas_solliciter,
                EXISTS (SELECT 1 FROM eleve_acces_famille_ferme f
                         WHERE f.etablissement_id = l.etablissement_id AND f.eleve_id = l.eleve_id) AS acces_ferme
           FROM ent_eleve_lien l
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter().map(|e| (e.lien_id, e)).collect())
}

fn jours_lisibles(jours: &[i16]) -> String {
    const NOMS: [&str; 7] = ["lun", "mar", "mer", "jeu", "ven", "sam", "dim"];
    jours
        .iter()
        .filter_map(|j| {
            usize::try_from(*j - 1)
                .ok()
                .and_then(|i| NOMS.get(i).copied())
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Coordonnées d'appel d'une personne : la fiche d'abord, le compte en repli.
#[derive(sqlx::FromRow)]
struct Appel {
    personne_id: Uuid,
    telephone: Option<String>,
    telephone_2: Option<String>,
    langue: Option<String>,
    accessibilite: Option<Vec<String>>,
}

impl PgEnt {
    async fn lecture_pour_personnel(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<LectureDossierAdmin, EntDbError> {
        if !Role::parse(role).map(Role::is_staff).unwrap_or(false) {
            return Err(EntDbError::Forbidden);
        }
        self.dossier_exiger_eleve(etab, actor, role, eleve_id)
            .await?;
        let lecture = self
            .lecture_dossier_admin(etab, actor, role, eleve_id)
            .await?;
        if !lecture.vue.f0 && !lecture.vue.r {
            return Err(EntDbError::Forbidden);
        }
        Ok(lecture)
    }

    /// ADM-60 : qui recevra un envoi de cette nature, et pourquoi (les autres avec la raison).
    pub async fn apercu_responsables_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve_id: Uuid,
        nature: &str,
    ) -> Result<ApercuDestinatairesDto, EntDbError> {
        let (droit, regle, raison_retenu) = match nature {
            "information" => (None, "Information générale : les responsables liés, sans interdiction.", "responsable lié à l'élève"),
            "bulletin" => (Some(DroitLien::Notes), "Bulletin, livret, décision de conseil : les responsables à qui les notes sont ouvertes.", "les notes lui sont ouvertes"),
            "vie_scolaire" => (Some(DroitLien::VieScolaire), "Absence, sanction : les responsables à qui la vie scolaire est ouverte.", "la vie scolaire lui est ouverte"),
            _ => return Err(invalide("nature d'envoi inconnue")),
        };
        let lecture = self
            .lecture_pour_personnel(etab, actor, role, eleve_id)
            .await?;
        if !lecture.vue.f0 {
            return Err(EntDbError::Forbidden);
        }
        self.tracer_lecture_conflit(etab, actor, role, eleve_id, &lecture.vue)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let retenus: HashMap<Uuid, crate::dossier_destinataires::DestinataireResponsable> =
            crate::dossier_destinataires::destinataires_responsables(
                &mut tx, etab, eleve_id, droit,
            )
            .await
            .map_err(db)?
            .into_iter()
            .map(|d| (d.personne_id, d))
            .collect();
        let etats = etats_tx(&mut tx, etab, eleve_id).await?;
        drop(tx);

        let mut destinataires = Vec::new();
        let mut sans_coordonnee = 0;
        for r in &lecture.responsables {
            let f1 = !r.masque.iter().any(|m| m.groupe == Groupe::F1);
            let retenu = retenus.get(&r.personne.id);
            let (mut email, mut telephone, mut canaux) = (None, None, Vec::new());
            let raison = match retenu {
                Some(d) => {
                    if d.email.is_some() {
                        canaux.push("courriel".to_string());
                    }
                    if d.telephone.is_some() {
                        canaux.push("sms".to_string());
                    }
                    if r.personne.user_id.is_some() {
                        canaux.push("ent".to_string());
                    }
                    if f1 {
                        email = d.email.clone();
                        telephone = d.telephone.clone();
                    }
                    if d.email.is_none() && d.telephone.is_none() {
                        sans_coordonnee += 1;
                        format!("{raison_retenu} ; ni e-mail ni téléphone utilisable (courrier)")
                    } else {
                        raison_retenu.to_string()
                    }
                }
                None => {
                    let e = etats.get(&r.lien_id);
                    if r.suspendu_le.is_some() {
                        "lien suspendu".to_string()
                    } else if e.is_some_and(|e| e.hors_dates) {
                        "lien hors de ses dates".to_string()
                    } else if e.is_some_and(|e| e.interdit) {
                        if lecture.vue.r {
                            "visé par une interdiction en cours".to_string()
                        } else {
                            MASQUE_PROTECTION.to_string()
                        }
                    } else if e.is_some_and(|e| e.ne_pas_solliciter) {
                        if lecture.vue.r {
                            "à ne pas solliciter".to_string()
                        } else {
                            MASQUE_PROTECTION.to_string()
                        }
                    } else if e.is_some_and(|e| e.acces_ferme) {
                        "élève sorti : l'espace de la famille est fermé".to_string()
                    } else {
                        "cette rubrique ne lui est pas ouverte".to_string()
                    }
                }
            };
            destinataires.push(DestinataireApercuDto {
                personne_id: r.personne.id,
                nom: r.personne.libelle(),
                lien: r.lien.clone(),
                retenu: retenu.is_some(),
                raison,
                email,
                telephone,
                canaux,
            });
        }
        destinataires.sort_by_key(|d| !d.retenu);
        Ok(ApercuDestinatairesDto {
            nature: nature.to_string(),
            regle: regle.to_string(),
            destinataires,
            sans_coordonnee,
        })
    }

    /// `joignables` : ordre d'appel (foyer du jour, autres titulaires, contacts d'urgence). Les interdictions et
    /// « ne pas solliciter » s'appliquent toujours, même en urgence.
    pub async fn joignables_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve_id: Uuid,
        motif: &str,
    ) -> Result<JoignablesDto, EntDbError> {
        let urgence = match motif {
            "urgence" => true,
            "absence" => false,
            _ => return Err(invalide("motif d'appel inconnu")),
        };
        let lecture = self
            .lecture_pour_personnel(etab, actor, role, eleve_id)
            .await?;
        self.tracer_lecture_conflit(etab, actor, role, eleve_id, &lecture.vue)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let date: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let majeur = self.eleve_est_majeur(etab, eleve_id, date).await?;
        let foyers: Vec<Uuid> =
            match foyers::foyer_du_jour_tx(&mut tx, etab, eleve_id, date).await? {
                FoyerDuJour::Un(f) => vec![f],
                FoyerDuJour::Plusieurs(v) => v,
                FoyerDuJour::Aucun => Vec::new(),
            };
        let membres: HashSet<Uuid> = sqlx::query_scalar::<_, Uuid>(
            "SELECT personne_id FROM ent_foyer_membre
              WHERE etablissement_id = $1 AND foyer_id = ANY($2) AND du <= $3 AND (au IS NULL OR au >= $3)",
        )
        .bind(etab)
        .bind(&foyers)
        .bind(date)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        // Appelables : aucune interdiction, jamais « ne pas solliciter » ; pour une absence, vie scolaire ouverte.
        let appelables: Vec<(Uuid, Option<Uuid>, bool)> = sqlx::query_as(
            "SELECT l.id, l.foyer_id, l.autorite_parentale
               FROM ent_eleve_lien_famille_sollicitable l
              WHERE l.etablissement_id = $1 AND l.eleve_id = $2
                AND ($3 OR EXISTS (SELECT 1 FROM ent_eleve_lien_rubrique v
                                    WHERE v.rubrique = 'vie_scolaire' AND v.etablissement_id = l.etablissement_id
                                      AND v.id = l.id))",
        )
        .bind(etab)
        .bind(eleve_id)
        .bind(urgence)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let appelables: HashMap<Uuid, (Option<Uuid>, bool)> = appelables
            .into_iter()
            .map(|(l, f, a)| (l, (f, a)))
            .collect();
        let etats = etats_tx(&mut tx, etab, eleve_id).await?;

        struct Candidat {
            rang_groupe: u8,
            tri: (u8, i16),
            groupe: &'static str,
            personne_id: Uuid,
            nom: String,
            relation: String,
            ferme: bool,
        }
        let mut candidats: Vec<Candidat> = Vec::new();
        let mut autres: Vec<Candidat> = Vec::new();
        let mut ecartes = Vec::new();
        for r in &lecture.responsables {
            let Some((foyer, autorite)) = appelables.get(&r.lien_id).copied() else {
                if let Some(e) = etats
                    .get(&r.lien_id)
                    .filter(|e| lecture.vue.r && (e.interdit || e.ne_pas_solliciter))
                {
                    ecartes.push(EcarteDto {
                        nom: r.personne.libelle(),
                        raison: if e.interdit {
                            "interdiction en cours"
                        } else {
                            "à ne pas solliciter"
                        }
                        .to_string(),
                    });
                }
                continue;
            };
            let du_jour =
                foyer.is_some_and(|f| foyers.contains(&f)) || membres.contains(&r.personne.id);
            let (rang_groupe, groupe) = if du_jour {
                (0, "foyer_du_jour")
            } else if autorite {
                (1, "titulaire")
            } else {
                (2, "autre_responsable")
            };
            let c = Candidat {
                rang_groupe,
                tri: (u8::from(!autorite), 0),
                groupe,
                personne_id: r.personne.id,
                nom: r.personne.libelle(),
                relation: r.lien.clone(),
                ferme: r.masque.iter().any(|m| m.groupe == Groupe::F1),
            };
            if rang_groupe < 2 {
                candidats.push(c)
            } else {
                autres.push(c)
            }
        }
        // Aucun foyer du jour ni titulaire : mieux vaut appeler un autre responsable que personne.
        if candidats.is_empty() {
            candidats = autres;
        }
        if urgence && lecture.vue.r {
            #[allow(clippy::type_complexity)]
            let contacts: Vec<(Uuid, i16, String, Uuid, String, Option<String>, bool, bool, bool)> = sqlx::query_as(
                "SELECT c.id, c.ordre, c.relation, p.id, p.nom, p.prenom,
                        EXISTS (SELECT 1 FROM ent_lien_interdictions(c.etablissement_id, c.eleve_id, c.id, p.id,
                                                                     c.created_at)) AS interdit,
                        EXISTS (SELECT 1 FROM ent_personne_reserve r
                                 WHERE r.etablissement_id = c.etablissement_id AND r.personne_id = p.id
                                   AND r.ne_pas_solliciter) AS ne_pas_solliciter,
                        EXISTS (SELECT 1 FROM ent_eleve_lien l
                                 WHERE l.etablissement_id = c.etablissement_id AND l.eleve_id = c.eleve_id
                                   AND l.personne_id = p.id
                                   AND (l.suspendu_le IS NOT NULL OR l.date_fin < $3)) AS lien_ecarte
                   FROM ent_eleve_contact_urgence c
                   JOIN ent_personne p ON p.id = c.personne_id AND p.etablissement_id = c.etablissement_id
                  WHERE c.etablissement_id = $1 AND c.eleve_id = $2 AND c.statut = 'valide' AND p.fusionnee_dans IS NULL
                  ORDER BY c.ordre, c.created_at, c.id",
            )
            .bind(etab)
            .bind(eleve_id)
            .bind(date)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            // Un responsable écarté ne revient pas comme « contact ».
            let responsables_ecartes: HashSet<Uuid> = lecture
                .responsables
                .iter()
                .filter(|r| {
                    etats
                        .get(&r.lien_id)
                        .is_some_and(|e| e.interdit || e.ne_pas_solliciter)
                })
                .map(|r| r.personne.id)
                .collect();
            for (_, ordre, relation, personne_id, nom, prenom, interdit, nps, lien_ecarte) in
                contacts
            {
                let nom = match prenom.filter(|p| !p.trim().is_empty()) {
                    Some(p) => format!("{p} {nom}"),
                    None => nom,
                };
                if interdit || nps || lien_ecarte || responsables_ecartes.contains(&personne_id) {
                    if !ecartes.iter().any(|e: &EcarteDto| e.nom == nom) {
                        ecartes.push(EcarteDto {
                            nom,
                            raison: match (interdit, nps, lien_ecarte) {
                                (false, true, _) => "à ne pas solliciter",
                                (false, false, true) => {
                                    "responsable dont le lien est suspendu ou terminé"
                                }
                                _ => "interdiction en cours",
                            }
                            .to_string(),
                        });
                    }
                    continue;
                }
                if candidats.iter().any(|c| c.personne_id == personne_id) {
                    continue;
                }
                candidats.push(Candidat {
                    rang_groupe: 3,
                    tri: (0, ordre),
                    groupe: "contact_urgence",
                    personne_id,
                    nom,
                    relation,
                    ferme: false,
                });
            }
        }
        candidats.sort_by_key(|c| (c.rang_groupe, c.tri));

        let ids: Vec<Uuid> = candidats.iter().map(|c| c.personne_id).collect();
        let appels: HashMap<Uuid, Appel> = sqlx::query_as::<_, Appel>(
            "SELECT p.id AS personne_id,
                    COALESCE(NULLIF(btrim(p.telephone), ''), NULLIF(btrim(u.telephone), '')) AS telephone,
                    NULLIF(btrim(p.telephone_2), '') AS telephone_2, pr.langue, pr.accessibilite
               FROM ent_personne p
               LEFT JOIN ent_user u ON u.id = p.user_id
               LEFT JOIN ent_personne_preference pr ON pr.personne_id = p.id
              WHERE p.etablissement_id = $1 AND p.id = ANY($2)",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .map(|a| (a.personne_id, a))
        .collect();
        let mut plages: HashMap<Uuid, Vec<String>> = HashMap::new();
        let lignes: Vec<(Uuid, Vec<i16>, String, String)> = sqlx::query_as(
            "SELECT personne_id, jours, to_char(de, 'HH24:MI'), to_char(a, 'HH24:MI')
               FROM ent_personne_plage_joignable
              WHERE etablissement_id = $1 AND personne_id = ANY($2) ORDER BY personne_id, ordre",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (p, jours, de, a) in lignes {
            plages
                .entry(p)
                .or_default()
                .push(format!("{} {de}-{a}", jours_lisibles(&jours)));
        }

        let contacts = candidats
            .into_iter()
            .zip(1u32..)
            .map(|(c, rang)| {
                let a = appels.get(&c.personne_id);
                let mut mentions = Vec::new();
                let acc = a.and_then(|a| a.accessibilite.clone()).unwrap_or_default();
                if acc.iter().any(|x| x == "interprete") {
                    mentions.push("Interprète nécessaire".to_string());
                }
                if acc.iter().any(|x| x == "pas_d_appel_vocal") {
                    mentions.push("Pas d'appel vocal : écrire (SMS)".to_string());
                }
                let telephone = a.filter(|_| !c.ferme).and_then(|a| a.telephone.clone());
                if c.ferme {
                    mentions.push("Numéro fermé à votre profil".to_string());
                } else if telephone.is_none() {
                    mentions.push("Aucun numéro connu".to_string());
                }
                ContactOrdonneDto {
                    rang,
                    groupe: c.groupe.to_string(),
                    personne_id: c.personne_id,
                    nom: c.nom,
                    relation: c.relation,
                    telephone_2: a.filter(|_| !c.ferme).and_then(|a| a.telephone_2.clone()),
                    telephone,
                    langue: a.and_then(|a| a.langue.clone()).filter(|l| l != "fr"),
                    mentions,
                    plages: plages.remove(&c.personne_id).unwrap_or_default(),
                }
            })
            .collect();
        Ok(JoignablesDto {
            motif: motif.to_string(),
            date,
            eleve_majeur: majeur,
            foyer_du_jour_connu: !foyers.is_empty(),
            contacts,
            a_ne_pas_appeler: ecartes,
            responsables_fermes: !lecture.vue.f0,
            contacts_urgence_fermes: urgence && !lecture.vue.r,
        })
    }
}
