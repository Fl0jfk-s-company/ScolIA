//! Découverte des spécialités : la direction ouvre une campagne avec des créneaux à places limitées ; chaque élève
//! (ou son responsable) choisit sans doublon ni chevauchement, puis valide. Les places sont comptées sous verrou.

use chrono::{Duration, NaiveDate, NaiveTime, Timelike};
use ent_auth::Role;
use ent_types::specialites::*;
use ent_types::transversaux::{ClasseTrvDto, PersonneTrvDto};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::evaluations::refus;
use crate::journal_scolarite::tracer;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::{db, introuvable};

fn administre(role: &str) -> bool {
    matches!(Role::parse(role), Some(Role::Admin | Role::Direction))
}

fn heure(s: &str) -> Result<NaiveTime, EntDbError> {
    let s = s.trim().replace('h', ":");
    let s = if s.ends_with(':') {
        format!("{s}00")
    } else {
        s
    };
    NaiveTime::parse_from_str(&s, "%H:%M").map_err(|_| refus("heure attendue au format 9:30"))
}

/// Découpe une plage en créneaux de `duree` minutes ; un reste trop court est ignoré.
fn decouper(
    debut: NaiveTime,
    fin: NaiveTime,
    duree: Option<i32>,
) -> Result<Vec<(NaiveTime, NaiveTime)>, EntDbError> {
    if fin <= debut {
        return Err(refus("la fin doit être après le début"));
    }
    let Some(d) = duree else {
        return Ok(vec![(debut, fin)]);
    };
    if !(5..=480).contains(&d) {
        return Err(refus("durée attendue entre 5 et 480 minutes"));
    }
    let minutes = |t: NaiveTime| (t.num_seconds_from_midnight() / 60) as i32;
    let mut out = Vec::new();
    let mut t = debut;
    while minutes(fin) - minutes(t) >= d {
        let suite = t + Duration::minutes(d.into());
        out.push((t, suite));
        t = suite;
    }
    if out.is_empty() {
        return Err(refus("la plage est plus courte que la durée d'un créneau"));
    }
    Ok(out)
}

/// L'élève du compte, ou les enfants dont le responsable suit la scolarité avec l'autorité parentale.
async fn mes_eleves(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    role: &str,
) -> Result<Vec<Uuid>, EntDbError> {
    let requete = match Role::parse(role) {
        Some(Role::Eleve) => "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
        Some(Role::Parent) => {
            "SELECT eleve_id FROM ent_eleve_lien_rubrique
              WHERE etablissement_id = $1 AND user_id = $2 AND rubrique = 'cahier' AND autorite_parentale"
        }
        _ => return Ok(vec![]),
    };
    sqlx::query_scalar(requete)
        .bind(etab)
        .bind(acteur)
        .fetch_all(conn)
        .await
        .map_err(db)
}

#[derive(sqlx::FromRow)]
struct Campagne {
    id: Uuid,
    titre: String,
    description: String,
    min_choix: i16,
    max_choix: i16,
    limite: Option<NaiveDate>,
    etat: String,
    ouverte: bool,
}

const CAMPAGNE: &str = "SELECT id, titre, description, min_choix, max_choix, limite, etat,
    (etat = 'ouverte' AND (limite IS NULL OR limite >= ent_aujourdhui_etab(etablissement_id))) AS ouverte
    FROM ent_spe_campagne WHERE etablissement_id = $1";

/// (élève, nom, classe) des élèves actuellement dans les classes de la campagne.
async fn concernes(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
) -> Result<Vec<(Uuid, String, String)>, EntDbError> {
    sqlx::query_as(
        "SELECT DISTINCT e.id, e.nom || ' ' || e.prenom, c.code
           FROM ent_spe_classe s
           JOIN ent_classe c ON c.id = s.classe_id AND c.etablissement_id = s.etablissement_id
           JOIN ent_affectation a ON a.classe_id = c.id AND a.etablissement_id = s.etablissement_id
                AND a.date_debut <= ent_aujourdhui_etab($1) AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1))
           JOIN ent_eleve e ON e.id = a.eleve_id AND e.etablissement_id = a.etablissement_id
          WHERE s.etablissement_id = $1 AND s.campagne_id = $2
          ORDER BY 3, 2",
    )
    .bind(etab)
    .bind(campagne)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// La campagne, et le droit de l'acteur d'agir pour cet élève : la gestion toujours, l'élève et sa famille tant
/// que la campagne est ouverte. La ligne de campagne est verrouillée : les écritures se suivent.
async fn agir_pour(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    role: &str,
    campagne: Uuid,
    eleve: Uuid,
) -> Result<Campagne, EntDbError> {
    if !administre(role)
        && !mes_eleves(&mut *conn, etab, acteur, role)
            .await?
            .contains(&eleve)
    {
        return Err(EntDbError::Forbidden);
    }
    let c: Campagne = sqlx::query_as(&format!("{CAMPAGNE} AND id = $2 FOR UPDATE"))
        .bind(etab)
        .bind(campagne)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
    if !concernes(&mut *conn, etab, campagne)
        .await?
        .iter()
        .any(|x| x.0 == eleve)
    {
        return Err(refus("cet élève n'est pas concerné par la campagne"));
    }
    if !administre(role) && !c.ouverte {
        return Err(refus("les choix sont fermés"));
    }
    Ok(c)
}

async fn est_valide(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
    eleve: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_spe_validation WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3)",
    )
    .bind(etab)
    .bind(campagne)
    .bind(eleve)
    .fetch_one(conn)
    .await
    .map_err(db)
}

impl PgEnt {
    /// Gestion : tout. Autres personnels : les campagnes, avec les inscrits de leurs seuls créneaux. Élèves et
    /// familles : les campagnes publiées qui concernent les leurs.
    pub async fn specialites_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<EcranSpeDto, EntDbError> {
        let r = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let admin = administre(role);
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let miens = mes_eleves(&mut tx, etab, acteur, role).await?;
        let campagnes: Vec<Campagne> = sqlx::query_as(&format!("{CAMPAGNE} ORDER BY cree_le DESC"))
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut vues = Vec::new();
        for c in campagnes {
            if !r.is_staff() && c.etat == "brouillon" {
                continue;
            }
            let tous = concernes(&mut tx, etab, c.id).await?;
            let visibles: Vec<_> = tous
                .into_iter()
                .filter(|x| admin || miens.contains(&x.0))
                .collect();
            if !r.is_staff() && visibles.is_empty() {
                continue;
            }
            // Élèves protégés : invisibles au personnel qui n'a pas le droit de les voir, et comptés.
            let ids: Vec<Uuid> = visibles.iter().map(|x| x.0).collect();
            let caches = self
                .eleves_caches_au_tiers(etab, acteur, role, &ids)
                .await?;
            let choix: Vec<(Uuid, Uuid, String, Uuid)> = sqlx::query_as(
                "SELECT ch.eleve_id, ch.creneau_id, e.nom || ' ' || e.prenom, coalesce(cr.animateur_id, '00000000-0000-0000-0000-000000000000'::uuid)
                   FROM ent_spe_choix ch
                   JOIN ent_spe_creneau cr ON cr.etablissement_id = ch.etablissement_id AND cr.id = ch.creneau_id
                   JOIN ent_eleve e ON e.etablissement_id = ch.etablissement_id AND e.id = ch.eleve_id
                  WHERE ch.etablissement_id = $1 AND ch.campagne_id = $2 ORDER BY 3",
            )
            .bind(etab)
            .bind(c.id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let valides: Vec<Uuid> = sqlx::query_scalar(
                "SELECT eleve_id FROM ent_spe_validation WHERE etablissement_id = $1 AND campagne_id = $2",
            )
            .bind(etab)
            .bind(c.id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let creneaux: Vec<(Uuid, String, Option<Uuid>, String, String, NaiveDate, NaiveTime, NaiveTime, i16)> = sqlx::query_as(
                "SELECT cr.id, cr.specialite, cr.animateur_id, coalesce(u.display_name, cr.animateur), cr.salle,
                        cr.jour, cr.debut, cr.fin, cr.places
                   FROM ent_spe_creneau cr LEFT JOIN ent_user u ON u.id = cr.animateur_id
                  WHERE cr.etablissement_id = $1 AND cr.campagne_id = $2 ORDER BY cr.jour, cr.debut, cr.specialite",
            )
            .bind(etab)
            .bind(c.id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let classes: Vec<(Uuid, String)> = sqlx::query_as(
                "SELECT c.id, c.code FROM ent_spe_classe s JOIN ent_classe c ON c.id = s.classe_id AND c.etablissement_id = s.etablissement_id
                  WHERE s.etablissement_id = $1 AND s.campagne_id = $2 ORDER BY c.code",
            )
            .bind(etab)
            .bind(c.id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let inscrits_ids: Vec<Uuid> = choix.iter().map(|x| x.0).collect();
            let inscrits_caches = self
                .eleves_caches_au_tiers(etab, acteur, role, &inscrits_ids)
                .await?;
            vues.push(CampagneSpeDto {
                masques: caches.len(),
                id: c.id,
                titre: c.titre,
                description: c.description,
                min_choix: c.min_choix,
                max_choix: c.max_choix,
                limite: c.limite,
                etat: c.etat,
                ouverte: c.ouverte,
                classes: classes
                    .into_iter()
                    .map(|(classe_id, code)| ClasseTrvDto {
                        classe_id,
                        code,
                        niveau: None,
                    })
                    .collect(),
                creneaux: creneaux
                    .into_iter()
                    .map(
                        |(id, specialite, anim, animateur, salle, jour, debut, fin, places)| {
                            let inscrits: Vec<&(Uuid, Uuid, String, Uuid)> =
                                choix.iter().filter(|x| x.1 == id).collect();
                            CreneauSpeDto {
                                id,
                                specialite,
                                animateur,
                                salle,
                                jour,
                                debut: debut.format("%H:%M").to_string(),
                                fin: fin.format("%H:%M").to_string(),
                                places,
                                pris: inscrits.len() as i64,
                                inscrits: if admin || (r.is_staff() && anim == Some(acteur)) {
                                    let mut noms: Vec<String> = inscrits
                                        .iter()
                                        .filter(|x| !inscrits_caches.contains(&x.0))
                                        .map(|x| x.2.clone())
                                        .collect();
                                    let n = inscrits.len() - noms.len();
                                    if n > 0 {
                                        noms.push(format!("{n} élève(s) non affiché(s)"));
                                    }
                                    noms
                                } else {
                                    vec![]
                                },
                            }
                        },
                    )
                    .collect(),
                eleves: visibles
                    .into_iter()
                    .filter(|x| !caches.contains(&x.0))
                    .map(|(eleve_id, nom, classe)| EleveSpeDto {
                        eleve_id,
                        nom,
                        classe,
                        choisis: choix
                            .iter()
                            .filter(|x| x.0 == eleve_id)
                            .map(|x| x.1)
                            .collect(),
                        valide: valides.contains(&eleve_id),
                    })
                    .collect(),
            });
        }
        let (classes, personnels) = if admin {
            let classes: Vec<(Uuid, String)> = sqlx::query_as(
                "SELECT c.id, c.code FROM ent_classe c JOIN ent_annee_scolaire y ON y.id = c.annee_id AND y.etablissement_id = c.etablissement_id
                  WHERE c.etablissement_id = $1 AND ent_aujourdhui_etab($1) BETWEEN y.date_debut AND y.date_fin ORDER BY c.code",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let personnels: Vec<(Uuid, String)> = sqlx::query_as(
                "SELECT u.id, coalesce(u.display_name, 'Sans nom') FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
                  WHERE m.etablissement_id = $1 AND m.role NOT IN ('parent', 'eleve') AND m.etat = 'ouvert'
                    AND (m.date_fin IS NULL OR m.date_fin >= ent_aujourdhui_etab($1)) ORDER BY 2",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            (
                classes
                    .into_iter()
                    .map(|(classe_id, code)| ClasseTrvDto {
                        classe_id,
                        code,
                        niveau: None,
                    })
                    .collect(),
                personnels
                    .into_iter()
                    .map(|(user_id, nom)| PersonneTrvDto { user_id, nom })
                    .collect(),
            )
        } else {
            (vec![], vec![])
        };
        tx.commit().await.map_err(db)?;
        Ok(EcranSpeDto {
            administre: admin,
            campagnes: vues,
            classes,
            personnels,
        })
    }

    pub async fn enregistrer_campagne_spe_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        id: Option<Uuid>,
        b: &CampagneSpeBody,
    ) -> Result<Uuid, EntDbError> {
        if !administre(role) {
            return Err(EntDbError::Forbidden);
        }
        let titre = b.titre.trim();
        if titre.is_empty() || titre.chars().count() > 160 || b.description.chars().count() > 2000 {
            return Err(refus(
                "titre obligatoire (160 caractères), présentation de 2 000 caractères au plus",
            ));
        }
        if !(1..=20).contains(&b.min_choix) || !(b.min_choix..=20).contains(&b.max_choix) {
            return Err(refus(
                "choix attendus entre 1 et 20, le maximum au moins égal au minimum",
            ));
        }
        if !["brouillon", "ouverte", "close"].contains(&b.etat.as_str()) {
            return Err(refus("état inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let nouveau = id.unwrap_or_else(Uuid::new_v4);
        let sql = if id.is_some() {
            "UPDATE ent_spe_campagne SET titre = $3, description = $4, min_choix = $5, max_choix = $6, limite = $7, etat = $8, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2"
        } else {
            "INSERT INTO ent_spe_campagne (etablissement_id, id, titre, description, min_choix, max_choix, limite, etat)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"
        };
        let n = sqlx::query(sql)
            .bind(etab)
            .bind(nouveau)
            .bind(titre)
            .bind(b.description.trim())
            .bind(b.min_choix)
            .bind(b.max_choix)
            .bind(b.limite)
            .bind(&b.etat)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        sqlx::query("DELETE FROM ent_spe_classe WHERE etablissement_id = $1 AND campagne_id = $2")
            .bind(etab)
            .bind(nouveau)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_spe_classe (etablissement_id, campagne_id, classe_id)
             SELECT $1, $2, id FROM ent_classe WHERE etablissement_id = $1 AND id = ANY($3)",
        )
        .bind(etab)
        .bind(nouveau)
        .bind(&b.classes)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(nouveau)
    }

    /// Ajoute un créneau, ou une série de même durée. Rend le nombre créé.
    pub async fn ajouter_creneaux_spe_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        campagne: Uuid,
        b: &CreneauxSpeBody,
    ) -> Result<usize, EntDbError> {
        if !administre(role) {
            return Err(EntDbError::Forbidden);
        }
        let specialite = b.specialite.trim();
        if specialite.is_empty() || specialite.chars().count() > 120 {
            return Err(refus("spécialité obligatoire (120 caractères)"));
        }
        if !(1..=500).contains(&b.places) {
            return Err(refus("nombre de places entre 1 et 500"));
        }
        if b.animateur.chars().count() > 160 || b.salle.chars().count() > 80 {
            return Err(refus("animateur ou salle trop long"));
        }
        let plages = decouper(heure(&b.debut)?, heure(&b.fin)?, b.duree_min)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let existe: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_spe_campagne WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        existe.ok_or_else(introuvable)?;
        if let Some(u) = b.animateur_id {
            let ok: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve'))",
            )
            .bind(etab)
            .bind(u)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !ok {
                return Err(refus(
                    "l'animateur doit être un personnel de l'établissement",
                ));
            }
        }
        for (debut, fin) in &plages {
            sqlx::query(
                "INSERT INTO ent_spe_creneau (id, etablissement_id, campagne_id, specialite, animateur_id, animateur, salle, jour, debut, fin, places)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(campagne)
            .bind(specialite)
            .bind(b.animateur_id)
            .bind(b.animateur.trim())
            .bind(b.salle.trim())
            .bind(b.jour)
            .bind(debut)
            .bind(fin)
            .bind(b.places)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(plages.len())
    }

    /// Supprime un créneau ; avec des inscrits, il faut confirmer (`forcer`) : leur validation est alors levée.
    pub async fn supprimer_creneau_spe_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        creneau: Uuid,
        forcer: bool,
    ) -> Result<(), EntDbError> {
        if !administre(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let campagne: Uuid = sqlx::query_scalar("SELECT campagne_id FROM ent_spe_creneau WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(creneau)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let inscrits: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_spe_choix WHERE etablissement_id = $1 AND creneau_id = $2",
        )
        .bind(etab)
        .bind(creneau)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if inscrits > 0 && !forcer {
            return Err(refus(
                "des élèves sont inscrits sur ce créneau : confirmez pour les en retirer",
            ));
        }
        if inscrits > 0 {
            let eleves: Vec<Uuid> = sqlx::query_scalar("SELECT eleve_id FROM ent_spe_choix WHERE etablissement_id = $1 AND creneau_id = $2")
                .bind(etab)
                .bind(creneau)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
            for e in eleves {
                tracer(
                    &mut tx,
                    etab,
                    acteur,
                    "specialites",
                    campagne,
                    Some(e),
                    "creneau_supprime",
                    "",
                )
                .await?;
            }
        }
        sqlx::query(
            "DELETE FROM ent_spe_validation WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id IN
                (SELECT eleve_id FROM ent_spe_choix WHERE etablissement_id = $1 AND creneau_id = $3)",
        )
        .bind(etab)
        .bind(campagne)
        .bind(creneau)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("DELETE FROM ent_spe_creneau WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(creneau)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    pub async fn choisir_creneau_spe_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        b: &ChoixSpeBody,
    ) -> Result<(), EntDbError> {
        if administre(role) {
            self.exiger_eleve_visible(etab, acteur, role, b.eleve_id)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (campagne, specialite, jour, debut, fin, places): (Uuid, String, NaiveDate, NaiveTime, NaiveTime, i16) = sqlx::query_as(
            "SELECT campagne_id, specialite, jour, debut, fin, places FROM ent_spe_creneau WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(b.creneau_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let c = agir_pour(&mut tx, etab, acteur, role, campagne, b.eleve_id).await?;
        if est_valide(&mut tx, etab, campagne, b.eleve_id).await? {
            return Err(refus(
                "les choix sont validés : rouvrez-les avant de les changer",
            ));
        }
        let cle = specialite
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        let actuels: Vec<(Uuid, String, NaiveDate, NaiveTime, NaiveTime)> = sqlx::query_as(
            "SELECT cr.id, ch.specialite_cle, cr.jour, cr.debut, cr.fin FROM ent_spe_choix ch
               JOIN ent_spe_creneau cr ON cr.etablissement_id = ch.etablissement_id AND cr.id = ch.creneau_id
              WHERE ch.etablissement_id = $1 AND ch.campagne_id = $2 AND ch.eleve_id = $3",
        )
        .bind(etab)
        .bind(campagne)
        .bind(b.eleve_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if actuels.iter().any(|x| x.1 == cle) {
            return Err(refus(
                "cette spécialité est déjà choisie : elle ne se prend qu'une fois",
            ));
        }
        if actuels
            .iter()
            .any(|x| x.2 == jour && debut < x.4 && x.3 < fin)
        {
            return Err(refus("ce créneau en chevauche un déjà choisi"));
        }
        if actuels.len() >= c.max_choix as usize {
            return Err(refus(
                "le nombre de choix est atteint : retirez-en un pour en changer",
            ));
        }
        let pris: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_spe_choix WHERE etablissement_id = $1 AND creneau_id = $2",
        )
        .bind(etab)
        .bind(b.creneau_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if pris >= i64::from(places) {
            return Err(refus("ce créneau est complet"));
        }
        sqlx::query(
            "INSERT INTO ent_spe_choix (etablissement_id, campagne_id, eleve_id, creneau_id, specialite_cle, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(etab)
        .bind(campagne)
        .bind(b.eleve_id)
        .bind(b.creneau_id)
        .bind(cle)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if administre(role) {
            tracer(
                &mut tx,
                etab,
                acteur,
                "specialites",
                campagne,
                Some(b.eleve_id),
                "choix_ajoute",
                &specialite,
            )
            .await?;
        }
        tx.commit().await.map_err(db)
    }

    /// La gestion peut retirer même après validation : la validation est alors levée.
    pub async fn retirer_choix_spe_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        b: &ChoixSpeBody,
    ) -> Result<(), EntDbError> {
        if administre(role) {
            self.exiger_eleve_visible(etab, acteur, role, b.eleve_id)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let campagne: Uuid = sqlx::query_scalar(
            "SELECT campagne_id FROM ent_spe_creneau WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(b.creneau_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        agir_pour(&mut tx, etab, acteur, role, campagne, b.eleve_id).await?;
        if !administre(role) && est_valide(&mut tx, etab, campagne, b.eleve_id).await? {
            return Err(refus(
                "les choix sont validés : rouvrez-les avant de les changer",
            ));
        }
        sqlx::query("DELETE FROM ent_spe_validation WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3")
            .bind(etab)
            .bind(campagne)
            .bind(b.eleve_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let n = sqlx::query("DELETE FROM ent_spe_choix WHERE etablissement_id = $1 AND eleve_id = $2 AND creneau_id = $3")
            .bind(etab)
            .bind(b.eleve_id)
            .bind(b.creneau_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        if administre(role) {
            tracer(
                &mut tx,
                etab,
                acteur,
                "specialites",
                campagne,
                Some(b.eleve_id),
                "choix_retire",
                "",
            )
            .await?;
        }
        tx.commit().await.map_err(db)
    }

    /// Valide (le nombre de choix doit atteindre le minimum) ou rouvre les choix d'un élève.
    pub async fn valider_choix_spe_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        b: &ValidationSpeBody,
    ) -> Result<(), EntDbError> {
        if administre(role) {
            self.exiger_eleve_visible(etab, acteur, role, b.eleve_id)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let c = agir_pour(&mut tx, etab, acteur, role, campagne, b.eleve_id).await?;
        if b.valider {
            let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_spe_choix WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3")
                .bind(etab)
                .bind(campagne)
                .bind(b.eleve_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if n < i64::from(c.min_choix) {
                return Err(refus("il manque des choix pour atteindre le minimum"));
            }
            sqlx::query(
                "INSERT INTO ent_spe_validation (etablissement_id, campagne_id, eleve_id, valide_par) VALUES ($1, $2, $3, $4)
                 ON CONFLICT DO NOTHING",
            )
            .bind(etab)
            .bind(campagne)
            .bind(b.eleve_id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        } else {
            sqlx::query("DELETE FROM ent_spe_validation WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3")
                .bind(etab)
                .bind(campagne)
                .bind(b.eleve_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        if administre(role) {
            let action = if b.valider {
                "choix_valides"
            } else {
                "choix_rouverts"
            };
            tracer(
                &mut tx,
                etab,
                acteur,
                "specialites",
                campagne,
                Some(b.eleve_id),
                action,
                "",
            )
            .await?;
        }
        tx.commit().await.map_err(db)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horaires_lus_et_plage_decoupee() {
        let (a, b) = (heure("9h30").unwrap(), heure("11:00").unwrap());
        assert_eq!(
            heure("9h").unwrap(),
            NaiveTime::from_hms_opt(9, 0, 0).unwrap()
        );
        assert_eq!(decouper(a, b, Some(40)).unwrap().len(), 2);
        assert_eq!(decouper(a, b, None).unwrap(), vec![(a, b)]);
        assert!(decouper(b, a, None).is_err());
        assert!(decouper(a, b, Some(120)).is_err());
    }
}
