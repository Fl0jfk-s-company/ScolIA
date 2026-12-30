//! Socle 9, lots X2c, X7 et X17 : ce que les écrans d'imports et d'exports lisent et écrivent.
//!
//! * historique des lots d'import (`imports.appliquer`) ;
//! * contrôle des données avant un export, et registre des exports produits (`exports.officiels`) ;
//! * annuaire sortant au format OneRoster 1.1 CSV (`exports.officiels` et `eleves.exporter`), **expérimental** : aucun
//!   responsable, aucun élève protégé.

use crate::calendrier_ics::MomentIcs;
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::echanges_ecrans::*;
use uuid::Uuid;

use crate::droits_remise::csv_cellule;
use crate::echanges_securite::PersonnesExport;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const INCOMPLETS_MONTRES: usize = 50;
const PLAFOND_ANNUAIRE: i64 = 20_000;

fn csv(entetes: &str, lignes: &[Vec<String>]) -> Vec<u8> {
    let mut out = String::from(entetes);
    out.push_str("\r\n");
    for l in lignes {
        out.push_str(
            &l.iter()
                .map(|c| csv_cellule(c))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push_str("\r\n");
    }
    out.into_bytes()
}

fn cellule_apple(v: &str) -> String {
    // Aucune formule si le fichier est ouvert dans un tableur, aucun saut de ligne.
    let v: String = v.chars().filter(|c| !c.is_control()).collect();
    let v = v.trim_start_matches(['=', '+', '-', '@']);
    if v.contains([',', ';', ' ', '"', '\\']) {
        format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        v.to_string()
    }
}

fn csv_apple(entetes: &str, lignes: &[Vec<String>]) -> Vec<u8> {
    let mut out = String::from(entetes);
    out.push('\n');
    for l in lignes {
        out.push_str(
            &l.iter()
                .map(|c| cellule_apple(c))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push('\n');
    }
    out.into_bytes()
}

/// Les fichiers de l'archive OneRoster, à partir des données déjà filtrées.
pub(crate) struct Annuaire {
    pub etablissement: (Uuid, String),
    pub annee: (Uuid, String, NaiveDate, NaiveDate),
    pub classes: Vec<(Uuid, String, String)>,
    /// identifiant, prénom, nom, adresse électronique, classes.
    pub eleves: Vec<(Uuid, String, String, String, Vec<Uuid>)>,
    pub enseignants: Vec<(Uuid, String, String, String, Vec<Uuid>)>,
}

impl Annuaire {
    pub(crate) fn fichiers(&self) -> Vec<(String, Vec<u8>)> {
        let org = self.etablissement.0.to_string();
        let annee = self.annee.0.to_string();
        let manifest = csv(
            "propertyName,value",
            &[
                ("manifest.version", "1.0"),
                ("oneroster.version", "1.1"),
                ("file.academicSessions", "bulk"),
                ("file.classes", "bulk"),
                ("file.courses", "bulk"),
                ("file.enrollments", "bulk"),
                ("file.orgs", "bulk"),
                ("file.users", "bulk"),
            ]
            .map(|(k, v)| vec![k.to_string(), v.to_string()]),
        );
        let orgs = csv(
            "sourcedId,status,dateLastModified,name,type,identifier,parentSourcedId",
            &[vec![
                org.clone(),
                String::new(),
                String::new(),
                self.etablissement.1.clone(),
                "school".into(),
                String::new(),
                String::new(),
            ]],
        );
        let sessions = csv(
            "sourcedId,status,dateLastModified,title,type,startDate,endDate,parentSourcedId,schoolYear",
            &[vec![
                annee.clone(),
                String::new(),
                String::new(),
                self.annee.1.clone(),
                "schoolYear".into(),
                self.annee.2.to_string(),
                self.annee.3.to_string(),
                String::new(),
                self.annee.3.format("%Y").to_string(),
            ]],
        );
        // Un cours par classe : ScolIA n'exporte pas la répartition par matière.
        let cours: Vec<Vec<String>> = self
            .classes
            .iter()
            .map(|(id, code, libelle)| {
                vec![
                    format!("cours-{id}"),
                    String::new(),
                    String::new(),
                    annee.clone(),
                    libelle.clone(),
                    code.clone(),
                    String::new(),
                    org.clone(),
                    String::new(),
                    String::new(),
                ]
            })
            .collect();
        let courses = csv(
            "sourcedId,status,dateLastModified,schoolYearSourcedId,title,courseCode,grades,orgSourcedId,subjects,subjectCodes",
            &cours,
        );
        let classes: Vec<Vec<String>> = self
            .classes
            .iter()
            .map(|(id, code, libelle)| {
                vec![
                    id.to_string(),
                    String::new(),
                    String::new(),
                    libelle.clone(),
                    String::new(),
                    format!("cours-{id}"),
                    code.clone(),
                    "homeroom".into(),
                    String::new(),
                    org.clone(),
                    annee.clone(),
                    String::new(),
                    String::new(),
                    String::new(),
                ]
            })
            .collect();
        let classes = csv(
            "sourcedId,status,dateLastModified,title,grades,courseSourcedId,classCode,classType,location,schoolSourcedId,termSourcedIds,subjects,subjectCodes,periods",
            &classes,
        );
        let mut users = Vec::new();
        let mut inscriptions = Vec::new();
        for (role, gens) in [("student", &self.eleves), ("teacher", &self.enseignants)] {
            for (id, prenom, nom, mail, ses_classes) in gens {
                users.push(vec![
                    id.to_string(),
                    String::new(),
                    String::new(),
                    "true".into(),
                    org.clone(),
                    role.into(),
                    if mail.is_empty() {
                        id.to_string()
                    } else {
                        mail.clone()
                    },
                    String::new(),
                    prenom.clone(),
                    nom.clone(),
                    String::new(),
                    String::new(),
                    mail.clone(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                ]);
                for c in ses_classes {
                    inscriptions.push(vec![
                        format!("{c}-{id}"),
                        String::new(),
                        String::new(),
                        c.to_string(),
                        org.clone(),
                        id.to_string(),
                        role.into(),
                        String::new(),
                        String::new(),
                        String::new(),
                    ]);
                }
            }
        }
        let users = csv(
            "sourcedId,status,dateLastModified,enabledUser,orgSourcedIds,role,username,userIds,givenName,familyName,middleName,identifier,email,sms,phone,agentSourcedIds,grades,password",
            &users,
        );
        let enrollments = csv(
            "sourcedId,status,dateLastModified,classSourcedId,schoolSourcedId,userSourcedId,role,primary,beginDate,endDate",
            &inscriptions,
        );
        [
            ("manifest.csv", manifest),
            ("orgs.csv", orgs),
            ("academicSessions.csv", sessions),
            ("courses.csv", courses),
            ("classes.csv", classes),
            ("users.csv", users),
            ("enrollments.csv", enrollments),
        ]
        .into_iter()
        .map(|(n, o)| (n.to_string(), o))
        .collect()
    }

    /// Apple School Manager, les six modèles CSV d'Apple (UTF-8, fins de ligne `\n`, guillemets échappés par `\`).
    /// Les en-têtes ne se renomment pas ; les noms de fichiers sont imposés.
    pub(crate) fn fichiers_apple(&self) -> Vec<(String, Vec<u8>)> {
        let lieu = self.etablissement.0.to_string();
        let lieux = vec![vec![lieu.clone(), self.etablissement.1.clone()]];
        let eleves: Vec<Vec<String>> = self
            .eleves
            .iter()
            .map(|(id, prenom, nom, mail, _)| {
                vec![
                    id.to_string(),
                    String::new(),
                    prenom.clone(),
                    String::new(),
                    nom.clone(),
                    String::new(),
                    mail.clone(),
                    mail.clone(),
                    String::new(),
                    lieu.clone(),
                ]
            })
            .collect();
        let personnel: Vec<Vec<String>> = self
            .enseignants
            .iter()
            .map(|(id, prenom, nom, mail, _)| {
                vec![
                    id.to_string(),
                    String::new(),
                    prenom.clone(),
                    String::new(),
                    nom.clone(),
                    mail.clone(),
                    mail.clone(),
                    lieu.clone(),
                ]
            })
            .collect();
        let cours: Vec<Vec<String>> = self
            .classes
            .iter()
            .map(|(id, code, libelle)| {
                vec![
                    format!("cours-{id}"),
                    code.clone(),
                    libelle.clone(),
                    lieu.clone(),
                ]
            })
            .collect();
        let classes: Vec<Vec<String>> = self
            .classes
            .iter()
            .map(|(id, code, _)| {
                // Trois professeurs au plus par classe dans le modèle de base.
                let mut profs: Vec<String> = self
                    .enseignants
                    .iter()
                    .filter(|e| e.4.contains(id))
                    .take(3)
                    .map(|e| e.0.to_string())
                    .collect();
                profs.resize(3, String::new());
                let mut l = vec![id.to_string(), code.clone(), format!("cours-{id}")];
                l.append(&mut profs);
                l.push(lieu.clone());
                l
            })
            .collect();
        let inscrits: Vec<Vec<String>> = self
            .eleves
            .iter()
            .flat_map(|(eleve, _, _, _, ses)| {
                ses.iter()
                    .map(move |c| vec![format!("{c}-{eleve}"), c.to_string(), eleve.to_string()])
            })
            .collect();
        [
            ("locations.csv", csv_apple("location_id,location_name", &lieux)),
            ("students.csv", csv_apple("person_id,person_number,first_name,middle_name,last_name,grade_level,email_address,sis_username,password_policy,location_id", &eleves)),
            ("staff.csv", csv_apple("person_id,person_number,first_name,middle_name,last_name,email_address,sis_username,location_id", &personnel)),
            ("courses.csv", csv_apple("course_id,course_number,course_name,location_id", &cours)),
            ("classes.csv", csv_apple("class_id,class_number,course_id,instructor_id,instructor_id_2,instructor_id_3,location_id", &classes)),
            ("rosters.csv", csv_apple("roster_id,class_id,student_id", &inscrits)),
        ]
        .into_iter()
        .map(|(n, o)| (n.to_string(), o))
        .collect()
    }

    /// Microsoft School Data Sync, format CSV v2.1 (fichiers obligatoires et classes).
    pub(crate) fn fichiers_sds(&self) -> Vec<(String, Vec<u8>)> {
        let org = self.etablissement.0.to_string();
        let orgs = csv(
            "sourcedId,name,type,parentSourcedId",
            &[vec![
                org.clone(),
                self.etablissement.1.clone(),
                "school".into(),
                String::new(),
            ]],
        );
        let (mut users, mut roles, mut inscriptions) = (Vec::new(), Vec::new(), Vec::new());
        for (role, gens) in [("student", &self.eleves), ("teacher", &self.enseignants)] {
            for (id, prenom, nom, mail, ses_classes) in gens {
                let identifiant = if mail.is_empty() {
                    id.to_string()
                } else {
                    mail.clone()
                };
                users.push(vec![
                    id.to_string(),
                    identifiant,
                    nom.clone(),
                    prenom.clone(),
                    String::new(),
                    mail.clone(),
                    String::new(),
                    String::new(),
                    String::new(),
                ]);
                roles.push(vec![
                    id.to_string(),
                    org.clone(),
                    role.into(),
                    String::new(),
                    String::new(),
                    "true".into(),
                    String::new(),
                    String::new(),
                ]);
                for c in ses_classes {
                    inscriptions.push(vec![c.to_string(), id.to_string(), role.into()]);
                }
            }
        }
        let classes: Vec<Vec<String>> = self
            .classes
            .iter()
            .map(|(id, code, libelle)| {
                vec![
                    id.to_string(),
                    org.clone(),
                    libelle.clone(),
                    String::new(),
                    String::new(),
                    code.clone(),
                ]
            })
            .collect();
        [
            ("orgs.csv", orgs),
            ("users.csv", csv("sourcedId,username,familyName,givenName,activeDirectoryMatchId,email,phone,sms,userNumber", &users)),
            ("roles.csv", csv("userSourcedId,orgSourcedId,role,sessionSourcedId,grade,isPrimary,roleStartDate,roleEndDate", &roles)),
            ("classes.csv", csv("sourcedId,orgSourcedId,title,sessionSourcedIds,courseSourcedId,code", &classes)),
            ("enrollments.csv", csv("classSourcedId,userSourcedId,role", &inscriptions)),
        ]
        .into_iter()
        .map(|(n, o)| (n.to_string(), o))
        .collect()
    }
}

impl PgEnt {
    /// Les 100 derniers lots d'import.
    pub async fn imports_historique_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<LotImportResumeDto>, EntDbError> {
        if !self
            .a_action_etablissement(etab, actor, role, Action::ImportsAppliquer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lots: Vec<(Uuid, String, String, String, DateTime<Utc>, i64, i64, i64)> = sqlx::query_as(
            "SELECT l.id, l.format, l.nom_fichier, l.statut, l.created_at, count(x.id), \
                    count(x.id) FILTER (WHERE x.statut = 'creee'), count(x.id) FILTER (WHERE x.statut = 'rejet') \
               FROM ent_import_lot l \
               LEFT JOIN ent_import_ligne x ON x.etablissement_id = l.etablissement_id AND x.lot_id = l.id \
              WHERE l.etablissement_id = $1 GROUP BY l.id ORDER BY l.created_at DESC, l.id LIMIT 100",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        Ok(lots
            .into_iter()
            .map(
                |(id, format, nom_fichier, statut, cree_le, nb_lignes, nb_creees, nb_rejets)| {
                    LotImportResumeDto {
                        id,
                        format,
                        nom_fichier,
                        statut,
                        cree_le,
                        nb_lignes,
                        nb_creees,
                        nb_rejets,
                    }
                },
            )
            .collect())
    }

    /// X18 : enregistre les refus d'un compte rendu pain.002 comme des rejets de prélèvement (`facturation.gerer`). Chaque
    /// rejet est enregistré pour lui-même : un échec n'empêche pas les autres, et il est nommé.
    pub async fn banque_traiter_retour_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contenu: &str,
    ) -> Result<RetourBanqueDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let cr = ent_bank::releve::pain002::lire_pain002(contenu)
            .map_err(|_| EntDbError::SaisieInvalide("fichier illisible : déposez le compte rendu pain.002 de la banque, en XML, détaillé par prélèvement"))?;
        let mut r = RetourBanqueDto {
            acceptes: cr.autres as i64,
            ..Default::default()
        };
        for rejet in cr.rejets {
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            let prelevement: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM ent_fac_sepa_prelevement WHERE etablissement_id = $1 AND end_to_end_id = $2 \
                  ORDER BY created_at DESC LIMIT 1",
            )
            .bind(etab)
            .bind(&rejet.end_to_end_id)
            .fetch_optional(&mut *tx)
            .await?;
            drop(tx);
            let Some(prelevement_id) = prelevement else {
                r.a_voir.push(format!(
                    "{} ({}) : aucun prélèvement de cette référence",
                    rejet.end_to_end_id, rejet.code
                ));
                continue;
            };
            let body = ent_types::paiements_rtransactions::EnregistrerRtransactionBody {
                type_rtransaction: "reject".into(),
                prelevement_id,
                code: rejet.code.clone(),
                recue_le: None,
                motif: None,
            };
            match self
                .enregistrer_rtransaction_for_actor(etab, actor, role, &body)
                .await
            {
                Ok(_) => r.enregistres += 1,
                // Une panne n'est pas un refus : on s'arrête (redéposer le fichier ne double rien).
                Err(e @ EntDbError::Sqlx(_)) => return Err(e),
                Err(e) => r
                    .a_voir
                    .push(format!("{} ({}) : {e}", rejet.end_to_end_id, rejet.code)),
            }
        }
        Ok(r)
    }

    /// X15 : reprend les événements d'un fichier .ics dans l'agenda (`agenda.evenements.creer`). Tout arrive en
    /// brouillon, visible de la seule personne qui importe jusqu'à publication. Un événement de même titre, même jour et
    /// même début n'est pas recréé ; un événement répété est signalé, pas repris.
    pub async fn agenda_importer_ics_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ImportAgendaBody,
    ) -> Result<RapportImportAgendaDto, EntDbError> {
        self.exiger_action_etab(etab, actor, role, Action::AgendaEvenementsCreer)
            .await?;
        let evenements = crate::calendrier_ics::lire_evenements_ics(&b.texte);
        if evenements.is_empty() {
            return Err(EntDbError::SaisieInvalide(
                "aucun événement lisible : déposez un fichier .ics",
            ));
        }
        if evenements.len() > 500 {
            return Err(EntDbError::SaisieInvalide(
                "plus de 500 événements : découpez le fichier",
            ));
        }
        let mut r = RapportImportAgendaDto {
            ecrit: !b.apercu,
            ..Default::default()
        };
        for e in evenements {
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            let tz = crate::agenda::tz_sql("$2");
            let mut murale = Vec::with_capacity(2);
            for m in [Some(e.debut), e.fin] {
                murale.push(match m {
                    Some(MomentIcs::Jour(j)) => Some((j, None)),
                    Some(MomentIcs::Local(h)) => Some((h.date(), Some(h.time()))),
                    Some(MomentIcs::Utc(h)) => {
                        let l: chrono::NaiveDateTime = sqlx::query_scalar(&format!(
                            "SELECT ($1::timestamp AT TIME ZONE 'UTC') AT TIME ZONE {tz}"
                        ))
                        .bind(h)
                        .bind(etab)
                        .fetch_one(&mut *tx)
                        .await?;
                        Some((l.date(), Some(l.time())))
                    }
                    None => None,
                });
            }
            let Some((jour, h_debut)) = murale[0] else {
                continue;
            };
            // DTEND est exclu pour les journées entières ; sans fin, un événement horaire dure une heure.
            let (jour_fin, h_fin) = match (h_debut, murale[1]) {
                (None, Some((j, None))) => {
                    (j.pred_opt().filter(|f| *f >= jour).unwrap_or(jour), None)
                }
                (None, _) => (jour, None),
                (Some(_), Some((j, Some(h)))) => (j, Some(h)),
                (Some(h), _) => {
                    let (f, reste) = h.overflowing_add_signed(chrono::Duration::hours(1));
                    (
                        if reste == 0 {
                            jour
                        } else {
                            jour.succ_opt().unwrap_or(jour)
                        },
                        Some(f),
                    )
                }
            };
            let titre: String = e.titre.chars().take(200).collect();
            let existe: bool = sqlx::query_scalar(&format!(
                "SELECT EXISTS (SELECT 1 FROM ent_agenda_evenement WHERE etablissement_id = $2 AND titre = $1 \
                    AND jour_debut = $3 AND ($4::time IS NULL AND journee_entiere OR (debut AT TIME ZONE {tz})::time = $4) \
                    AND statut <> 'annule')"
            ))
            .bind(&titre)
            .bind(etab)
            .bind(jour)
            .bind(h_debut)
            .fetch_one(&mut *tx)
            .await?;
            drop(tx);
            let etat = if e.repete {
                "repete"
            } else if existe {
                "deja_la"
            } else if b.apercu {
                "a_ajouter"
            } else {
                let n = ent_types::agenda::NouvelEvenement {
                    type_code: b.type_code.clone(),
                    titre: titre.clone(),
                    description: e.description.map(|d| d.chars().take(4000).collect()),
                    jour,
                    jour_fin: Some(jour_fin),
                    heure_debut: h_debut,
                    heure_fin: h_fin,
                    salle_id: None,
                    lieu_texte: e.lieu.map(|l| l.chars().take(200).collect()),
                    confidentialite: None,
                    invites: Vec::new(),
                    coupon: None,
                };
                match self.agenda_creer_evenement(etab, actor, role, n).await {
                    Ok(_) => {
                        r.ajoutes += 1;
                        "ajoute"
                    }
                    Err(EntDbError::SaisieInvalide(_)) => "illisible",
                    Err(autre) => return Err(autre),
                }
            };
            r.lignes.push(LigneImportAgendaDto {
                titre,
                jour,
                etat: etat.into(),
            });
        }
        Ok(r)
    }

    /// Ce qui manque aux élèves présents (d'une classe ou de l'établissement) avant un export. Les élèves protégés ne
    /// sont comptés nulle part.
    pub async fn exports_precontrole_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        classe: Option<&str>,
    ) -> Result<PreControleExportDto, EntDbError> {
        self.exiger_export_officiel(etab, actor, role).await?;
        let classe = classe.map(str::trim).filter(|c| !c.is_empty());
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let eleves: Vec<(Uuid, String, String, Option<String>, Option<String>, Option<NaiveDate>, Option<String>)> =
            sqlx::query_as(
                "SELECT e.id, e.nom, e.prenom, e.classe, e.ine, e.date_naissance, e.sexe FROM ent_eleve e \
                  WHERE e.etablissement_id = $1 AND e.fusionne_dans IS NULL AND e.status = 'actif' \
                    AND NOT ent_eleve_confidentiel($1, e.id) AND ($2::text IS NULL OR lower(e.classe) = lower($2)) \
                  ORDER BY lower(e.classe) NULLS LAST, lower(e.nom), lower(e.prenom), e.id",
            )
            .bind(etab)
            .bind(classe)
            .fetch_all(&mut *tx)
            .await?;
        let classes: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT classe FROM ent_eleve WHERE etablissement_id = $1 AND status = 'actif' \
                AND fusionne_dans IS NULL AND COALESCE(classe, '') <> '' ORDER BY classe",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        let vide = |v: &Option<String>| v.as_deref().is_none_or(|s| s.trim().is_empty());
        let mut r = PreControleExportDto {
            nb_eleves: eleves.len() as i64,
            sans_ine: 0,
            sans_date_naissance: 0,
            sans_sexe: 0,
            incomplets: Vec::new(),
            classes,
        };
        for (id, nom, prenom, classe, ine, naissance, sexe) in eleves {
            let mut manques = Vec::new();
            if vide(&ine) {
                r.sans_ine += 1;
                manques.push("INE".to_string());
            }
            if naissance.is_none() {
                r.sans_date_naissance += 1;
                manques.push("date de naissance".to_string());
            }
            if vide(&sexe) {
                r.sans_sexe += 1;
                manques.push("sexe".to_string());
            }
            if !manques.is_empty() && r.incomplets.len() < INCOMPLETS_MONTRES {
                r.incomplets.push(EleveIncompletDto {
                    id,
                    nom,
                    prenom,
                    classe,
                    manques,
                });
            }
        }
        Ok(r)
    }

    /// Les 100 derniers exports produits.
    pub async fn exports_registre_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<ExportTraceDto>, EntDbError> {
        self.exiger_export_officiel(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Vec<(String, String, Option<i32>, Option<String>, DateTime<Utc>)> = sqlx::query_as(
            "SELECT x.type_export, x.perimetre, x.nb_personnes, COALESCE(NULLIF(btrim(u.display_name), ''), u.email), \
                    x.cree_le FROM ent_ech_export x LEFT JOIN ent_user u ON u.id = x.cree_par \
              WHERE x.etablissement_id = $1 ORDER BY x.cree_le DESC, x.id LIMIT 100",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        Ok(l.into_iter()
            .map(
                |(type_export, perimetre, nb_personnes, par, le)| ExportTraceDto {
                    type_export,
                    perimetre,
                    nb_personnes,
                    par,
                    le,
                },
            )
            .collect())
    }

    /// Annuaire de l'année courante au format OneRoster 1.1 CSV (archive ZIP), aussi accepté par Apple School Manager :
    /// élèves présents et enseignants, jamais les responsables, les élèves protégés, les agents à identité restreinte,
    /// partis ou au compte fermé. L'export est inscrit au registre avant d'être servi.
    pub async fn exports_oneroster_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<u8>, EntDbError> {
        let a = self.annuaire_a(etab, actor, role).await?;
        self.livrer_annuaire(etab, actor, "oneroster", &a, a.fichiers())
            .await
    }

    /// Le même annuaire au format Microsoft School Data Sync v2.1.
    pub async fn exports_sds_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<u8>, EntDbError> {
        let a = self.annuaire_a(etab, actor, role).await?;
        self.livrer_annuaire(etab, actor, "sds", &a, a.fichiers_sds())
            .await
    }

    /// Le même annuaire avec les modèles CSV d'Apple School Manager.
    pub async fn exports_apple_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<u8>, EntDbError> {
        let a = self.annuaire_a(etab, actor, role).await?;
        self.livrer_annuaire(etab, actor, "apple", &a, a.fichiers_apple())
            .await
    }

    async fn livrer_annuaire(
        &self,
        etab: Uuid,
        actor: Uuid,
        type_export: &str,
        a: &Annuaire,
        fichiers: Vec<(String, Vec<u8>)>,
    ) -> Result<Vec<u8>, EntDbError> {
        let qui = a
            .eleves
            .iter()
            .map(|e| ("eleve", e.0))
            .chain(a.enseignants.iter().map(|e| ("compte", e.0)))
            .collect();
        let octets = ent_object::zip::ecrire(&fichiers).ok_or(EntDbError::SaisieInvalide(
            "annuaire trop volumineux pour un export en un fichier",
        ))?;
        self.exports_tracer_a(
            etab,
            actor,
            type_export,
            "établissement, année courante",
            PersonnesExport::Liste(qui),
        )
        .await?;
        Ok(octets)
    }

    async fn annuaire_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Annuaire, EntDbError> {
        self.exiger_export_officiel(etab, actor, role).await?;
        if !self
            .a_action_etablissement(etab, actor, role, Action::ElevesExporter)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let annee =
            self.referentiel_annee_courante(etab)
                .await?
                .ok_or(EntDbError::SaisieInvalide(
                    "aucune année scolaire courante : la choisir avant d'exporter",
                ))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let nom: String = sqlx::query_scalar("SELECT nom FROM ent_etablissement WHERE id = $1")
            .bind(etab)
            .fetch_optional(&mut *tx)
            .await?
            .unwrap_or_else(|| "Établissement".to_string());
        let classes: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT id, code, libelle FROM ent_classe WHERE etablissement_id = $1 AND annee_id = $2 ORDER BY code",
        )
        .bind(etab)
        .bind(annee.id)
        .fetch_all(&mut *tx)
        .await?;
        let eleves: Vec<(Uuid, String, String, String, Option<Uuid>)> = sqlx::query_as(
            "SELECT e.id, e.prenom, e.nom, COALESCE(u.email, ''), c.id FROM ent_eleve e \
               LEFT JOIN ent_eleve_compte k ON k.etablissement_id = e.etablissement_id AND k.eleve_id = e.id \
               LEFT JOIN ent_user u ON u.id = k.user_id \
               LEFT JOIN ent_classe c ON c.etablissement_id = e.etablissement_id AND c.annee_id = $2 \
                    AND lower(c.code) = lower(e.classe) \
              WHERE e.etablissement_id = $1 AND e.fusionne_dans IS NULL AND e.status = 'actif' \
                AND NOT ent_eleve_confidentiel($1, e.id) ORDER BY lower(e.nom), lower(e.prenom), e.id LIMIT $3",
        )
        .bind(etab)
        .bind(annee.id)
        .bind(PLAFOND_ANNUAIRE + 1)
        .fetch_all(&mut *tx)
        .await?;
        if eleves.len() as i64 > PLAFOND_ANNUAIRE {
            return Err(EntDbError::SaisieInvalide(
                "annuaire trop volumineux pour un export en un fichier",
            ));
        }
        let services: Vec<(Uuid, String, String, Uuid)> = sqlx::query_as(
            "SELECT DISTINCT u.id, COALESCE(u.display_name, ''), u.email, s.classe_id FROM ent_service_enseignement s \
               JOIN ent_user u ON u.id = s.prof_user_id \
              WHERE s.etablissement_id = $1 AND s.annee_id = $2 AND s.classe_id IS NOT NULL \
                AND NOT EXISTS (SELECT 1 FROM ent_membership m WHERE m.etablissement_id = $1 AND m.user_id = u.id \
                      AND (m.etat = 'ferme' OR m.date_fin < ent_jour_etablissement($1))) \
                AND NOT EXISTS (SELECT 1 FROM ent_personne p \
                      JOIN ent_agent a ON a.etablissement_id = p.etablissement_id AND a.personne_id = p.id \
                      WHERE p.etablissement_id = $1 AND p.user_id = u.id \
                        AND (a.identite_restreinte OR ent_agent_etat($1, a.id, ent_jour_etablissement($1)) = 'parti')) \
              ORDER BY 2, 1",
        )
        .bind(etab)
        .bind(annee.id)
        .fetch_all(&mut *tx)
        .await?;
        drop(tx);
        let mut enseignants: Vec<(Uuid, String, String, String, Vec<Uuid>)> = Vec::new();
        for (id, affiche, mail, classe) in services {
            match enseignants.iter_mut().find(|e| e.0 == id) {
                Some(e) => e.4.push(classe),
                None => {
                    // Le compte ne porte qu'un nom affiché : dernier mot pour le nom, le reste pour le prénom.
                    let (prenom, nom) = affiche
                        .trim()
                        .rsplit_once(' ')
                        .unwrap_or(("", affiche.trim()));
                    enseignants.push((id, prenom.to_string(), nom.to_string(), mail, vec![classe]));
                }
            }
        }
        Ok(Annuaire {
            etablissement: (etab, nom),
            annee: (annee.id, annee.libelle, annee.date_debut, annee.date_fin),
            classes,
            eleves: eleves
                .into_iter()
                .map(|(id, p, n, m, c)| (id, p, n, m, c.into_iter().collect()))
                .collect(),
            enseignants,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_oneroster_complete_et_sans_formule() {
        let classe = Uuid::new_v4();
        let d = |m, j| NaiveDate::from_ymd_opt(2026, m, j).unwrap();
        let a = Annuaire {
            etablissement: (Uuid::new_v4(), "Collège".into()),
            annee: (Uuid::new_v4(), "2026-2027".into(), d(9, 1), d(12, 31)),
            classes: vec![(classe, "6A".into(), "Sixième A".into())],
            eleves: vec![(
                Uuid::new_v4(),
                "=cmd".into(),
                "Martin".into(),
                String::new(),
                vec![classe],
            )],
            enseignants: vec![(
                Uuid::new_v4(),
                "Lou".into(),
                "Petit".into(),
                "lou@ex.fr".into(),
                vec![classe],
            )],
        };
        let sds = a.fichiers_sds();
        assert_eq!(sds.len(), 5);
        assert!(sds
            .iter()
            .any(|x| x.0 == "roles.csv" && String::from_utf8_lossy(&x.1).contains("teacher")));
        let apple = a.fichiers_apple();
        assert_eq!(apple.len(), 6);
        for (nom, o) in &apple {
            let t = String::from_utf8(o.clone()).unwrap();
            assert!(!t.contains('\r') && !t.contains(",=cmd"), "{nom}");
            let n = t.lines().next().unwrap().matches(',').count();
            assert!(t.lines().all(|l| l.matches(',').count() == n), "{nom}");
        }
        assert_eq!(cellule_apple("Sixième \"A\""), "\"Sixième \\\"A\\\"\"");
        let f = a.fichiers();
        assert_eq!(f.len(), 7);
        let texte =
            |n: &str| String::from_utf8(f.iter().find(|x| x.0 == n).unwrap().1.clone()).unwrap();
        assert_eq!(texte("enrollments.csv").lines().count(), 3);
        assert_eq!(texte("users.csv").lines().count(), 3);
        // Une cellule qui commencerait une formule de tableur est neutralisée.
        assert!(!texte("users.csv").contains(",=cmd"));
        // Chaque ligne a autant de colonnes que son en-tête.
        for (nom, o) in &f {
            let t = String::from_utf8(o.clone()).unwrap();
            let n = t.lines().next().unwrap().matches(',').count();
            assert!(t.lines().all(|l| l.matches(',').count() == n), "{nom}");
        }
    }
}
