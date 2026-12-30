//! Partenariats et offres : catalogue public, inscriptions des familles depuis leur compte, suivi par l'équipe
//! (`periscolaire.gerer`). Les places sont décidées sous verrou, offre par offre.

use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::partenariats::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::accueil_public::{invitation_ics, mettre_en_file, tracer, Message};
use crate::inscriptions::{commit, db, invalide, normaliser_email};
use crate::portes_ouvertes::ligne_csv;
use crate::rdv_inscription::{destinataires, texte};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::Quota;

const QUESTIONS_MAX: usize = 10;
const LOT_MAX: i64 = 200;
/// Gestes d'une famille qui partent en courriel, par compte et par heure.
const QUOTA_FAMILLE: Quota = Quota::new(20, 3600);

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

fn conflit(message: &'static str) -> EntDbError {
    EntDbError::Refus(crate::RefusMetier::Conflit, message)
}

#[derive(sqlx::FromRow, Clone)]
struct Offre {
    id: Uuid,
    slug: String,
    statut: String,
    titre: String,
    partenaire: String,
    resume: String,
    description: String,
    categorie: String,
    niveaux: Vec<String>,
    tarif: String,
    contact: String,
    engagement: String,
    signature_requise: bool,
    questions: Vec<String>,
    places_max: Option<i32>,
    ouverture_le: Option<DateTime<Utc>>,
    cloture_le: Option<DateTime<Utc>>,
    inscription_en_ligne: bool,
    catalogue_public: bool,
    destinataires: Vec<String>,
    inscrits: i64,
    a_valider: i64,
}

const SELECTION: &str = "SELECT o.id, o.slug, o.statut, o.titre, o.partenaire, o.resume, o.description, o.categorie,
        o.niveaux, o.tarif, o.contact, o.engagement, o.signature_requise, o.questions, o.places_max, o.ouverture_le,
        o.cloture_le, o.inscription_en_ligne, o.catalogue_public, o.destinataires,
        (SELECT count(*) FROM ent_part_inscription i WHERE i.etablissement_id = o.etablissement_id
            AND i.offre_id = o.id AND i.statut IN ('soumise', 'validee')) AS inscrits,
        (SELECT count(*) FROM ent_part_inscription i WHERE i.etablissement_id = o.etablissement_id
            AND i.offre_id = o.id AND i.statut = 'soumise') AS a_valider
   FROM ent_part_offre o WHERE o.etablissement_id = $1";

impl Offre {
    fn fiche(&self) -> PartOffreBody {
        PartOffreBody {
            titre: self.titre.clone(),
            partenaire: self.partenaire.clone(),
            resume: self.resume.clone(),
            description: self.description.clone(),
            categorie: self.categorie.clone(),
            niveaux: self.niveaux.clone(),
            tarif: self.tarif.clone(),
            contact: self.contact.clone(),
            engagement: self.engagement.clone(),
            signature_requise: self.signature_requise,
            questions: self.questions.clone(),
            places_max: self.places_max,
            ouverture_le: self.ouverture_le,
            cloture_le: self.cloture_le,
            inscription_en_ligne: self.inscription_en_ligne,
            catalogue_public: self.catalogue_public,
            destinataires: self.destinataires.clone(),
        }
    }

    fn dto(&self) -> PartOffreDto {
        PartOffreDto {
            id: self.id,
            slug: self.slug.clone(),
            statut: self.statut.clone(),
            fiche: self.fiche(),
            inscrits: self.inscrits,
            a_valider: self.a_valider,
        }
    }

    fn places_restantes(&self) -> Option<i64> {
        self.places_max
            .map(|m| (i64::from(m) - self.inscrits).max(0))
    }

    /// La famille peut-elle s'inscrire ou changer son inscription maintenant ?
    fn ouverte(&self, maintenant: DateTime<Utc>) -> bool {
        self.statut == "publie"
            && self.inscription_en_ligne
            && self.ouverture_le.is_none_or(|d| d <= maintenant)
            && self.cloture_le.is_none_or(|d| d > maintenant)
    }

    fn publique(&self, dates: Vec<PartDateDto>) -> PartPubliqueDto {
        PartPubliqueDto {
            id: self.id,
            slug: self.slug.clone(),
            titre: self.titre.clone(),
            partenaire: self.partenaire.clone(),
            resume: self.resume.clone(),
            description: self.description.clone(),
            categorie: self.categorie.clone(),
            niveaux: self.niveaux.clone(),
            tarif: self.tarif.clone(),
            contact: self.contact.clone(),
            engagement: self.engagement.clone(),
            signature_requise: self.signature_requise,
            questions: self.questions.clone(),
            places_restantes: self.places_restantes(),
            inscription_en_ligne: self.inscription_en_ligne,
            ouverte: self.ouverte(Utc::now()),
            ouverture_le: self.ouverture_le,
            cloture_le: self.cloture_le,
            dates,
        }
    }
}

async fn offre_tx(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<Offre, EntDbError> {
    sqlx::query_as(&format!("{SELECTION} AND o.id = $2"))
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

async fn verrouiller(conn: &mut PgConnection, offre: Uuid) -> Result<(), EntDbError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!("part:{offre}"))
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(())
}

async fn dates_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    offre: Uuid,
) -> Result<Vec<PartDateDto>, EntDbError> {
    type L = (
        Uuid,
        String,
        String,
        DateTime<Utc>,
        DateTime<Utc>,
        String,
        Option<i32>,
        bool,
        i64,
    );
    let l: Vec<L> = sqlx::query_as(
        "SELECT d.id, d.nature, d.titre, d.debut, d.fin, d.lieu, d.places, d.annule,
                (SELECT count(*) FROM ent_part_inscription i WHERE i.etablissement_id = d.etablissement_id
                    AND i.creneau_id = d.id AND i.statut IN ('soumise', 'validee'))
           FROM ent_part_date d WHERE d.etablissement_id = $1 AND d.offre_id = $2 ORDER BY d.debut",
    )
    .bind(etab)
    .bind(offre)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|x| PartDateDto {
            id: x.0,
            nature: x.1,
            titre: x.2,
            debut: x.3,
            fin: x.4,
            lieu: x.5,
            places: x.6,
            annule: x.7,
            pris: x.8,
            passe: x.3 <= Utc::now(),
        })
        .collect())
}

#[derive(sqlx::FromRow)]
struct Ligne {
    id: Uuid,
    offre_id: Uuid,
    offre: String,
    eleve_id: Uuid,
    eleve: String,
    classe: String,
    creneau_id: Option<Uuid>,
    statut: String,
    paiement: String,
    reponses: Vec<String>,
    signature: String,
    contact_email: String,
    note: String,
    cree_le: DateTime<Utc>,
    cree_par_user_id: Uuid,
}

impl Ligne {
    fn dto(self) -> PartInscriptionDto {
        PartInscriptionDto {
            id: self.id,
            offre_id: self.offre_id,
            offre: self.offre,
            eleve_id: self.eleve_id,
            eleve: self.eleve,
            classe: self.classe,
            creneau_id: self.creneau_id,
            statut: self.statut,
            paiement: self.paiement,
            reponses: self.reponses,
            signature: self.signature,
            contact_email: self.contact_email,
            note: self.note,
            cree_le: self.cree_le,
        }
    }
}

const INSCRIPTIONS: &str = "SELECT i.id, i.offre_id, o.titre AS offre, i.eleve_id,
        btrim(e.nom || ' ' || e.prenom) AS eleve, coalesce(e.classe, '') AS classe, i.creneau_id, i.statut,
        i.paiement, i.reponses, i.signature, i.contact_email, i.note, i.cree_le, i.cree_par_user_id
   FROM ent_part_inscription i
   JOIN ent_part_offre o ON o.etablissement_id = i.etablissement_id AND o.id = i.offre_id
   JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id AND e.id = i.eleve_id
  WHERE i.etablissement_id = $1";

async fn inscriptions_offre(
    conn: &mut PgConnection,
    etab: Uuid,
    offre: Uuid,
) -> Result<Vec<PartInscriptionDto>, EntDbError> {
    let l: Vec<Ligne> = sqlx::query_as(&format!(
        "{INSCRIPTIONS} AND i.offre_id = $2 ORDER BY e.nom, e.prenom, i.cree_le"
    ))
    .bind(etab)
    .bind(offre)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter().map(Ligne::dto).collect())
}

async fn niveau_eleve(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<String, EntDbError> {
    let n: Option<Option<String>> = sqlx::query_scalar(
        "SELECT c.niveau FROM ent_eleve e
           JOIN ent_classe c ON c.etablissement_id = e.etablissement_id AND c.code = e.classe
          WHERE e.etablissement_id = $1 AND e.id = $2 ORDER BY c.created_at DESC LIMIT 1",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(n.flatten().unwrap_or_default())
}

/// Créneau de l'offre, non annulé et pas complet (`sauf` : l'inscription qu'on déplace ne compte pas).
async fn creneau_libre(
    conn: &mut PgConnection,
    etab: Uuid,
    offre: Uuid,
    creneau: Uuid,
    sauf: Option<Uuid>,
    a_venir_seulement: bool,
) -> Result<(), EntDbError> {
    let l: Option<(Option<i32>, bool, DateTime<Utc>, i64)> = sqlx::query_as(
        "SELECT d.places, d.annule, d.debut,
                (SELECT count(*) FROM ent_part_inscription i WHERE i.etablissement_id = d.etablissement_id
                    AND i.creneau_id = d.id AND i.statut IN ('soumise', 'validee') AND i.id IS DISTINCT FROM $4)
           FROM ent_part_date d
          WHERE d.etablissement_id = $1 AND d.offre_id = $2 AND d.id = $3 AND d.nature = 'creneau'",
    )
    .bind(etab)
    .bind(offre)
    .bind(creneau)
    .bind(sauf)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    let (places, annule, debut, pris) = l.ok_or_else(introuvable)?;
    if annule {
        return Err(conflit("ce créneau est annulé"));
    }
    // La famille ne prend pas un créneau déjà passé ; l'équipe peut placer après coup.
    if a_venir_seulement && debut <= Utc::now() {
        return Err(conflit("ce créneau est passé, choisissez-en un autre"));
    }
    if places.is_some_and(|p| pris >= i64::from(p)) {
        return Err(conflit("ce créneau est complet, choisissez-en un autre"));
    }
    Ok(())
}

/// L'offre a-t-elle encore des créneaux à venir (et donc un choix à faire) ?
async fn creneau_a_choisir(
    conn: &mut PgConnection,
    etab: Uuid,
    offre: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_part_date WHERE etablissement_id = $1 AND offre_id = $2
            AND nature = 'creneau' AND NOT annule AND debut > now())",
    )
    .bind(etab)
    .bind(offre)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Le compte qui a fait l'inscription suit-il encore cet enfant ? Même règle que `part_enfants` (D-342).
/// `i` désigne la ligne d'inscription.
const AUTEUR_AUTORISE: &str = "EXISTS (SELECT 1 FROM ent_eleve_lien_rubrique r
    WHERE r.etablissement_id = i.etablissement_id AND r.eleve_id = i.eleve_id AND r.user_id = i.cree_par_user_id
      AND r.rubrique = 'activites' AND NOT r.restreint AND r.autorite_parentale)";

/// Annule les courriels en attente dont l'auteur de l'inscription n'a plus le droit de suivre l'enfant
/// (interdiction posée après la mise en file) : ils diraient où et quand le trouver.
pub(crate) async fn retirer_envois_interdits(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(&format!(
        "UPDATE ent_accueil_public_envoi e
            SET statut = 'echec', destinataire = '', sujet = '', corps = '', ics = NULL
          WHERE e.etablissement_id = $1 AND e.statut = 'a_envoyer' AND e.part_inscription_id IS NOT NULL
            AND NOT EXISTS (SELECT 1 FROM ent_part_inscription i
                  WHERE i.etablissement_id = e.etablissement_id AND i.id = e.part_inscription_id
                    AND {AUTEUR_AUTORISE})"
    ))
    .bind(etab)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Courriel à la famille d'une inscription (sans nom : l'adresse est celle qu'elle a donnée). Si son auteur ne
/// suit plus l'enfant (ou si l'équipe a inscrit), rien ne part à cette adresse : les responsables autorisés sont
/// prévenus dans l'application.
async fn prevenir(
    conn: &mut PgConnection,
    etab: Uuid,
    inscription: Uuid,
    message: &str,
) -> Result<(), EntDbError> {
    type L = (
        String,
        String,
        Option<Uuid>,
        Option<DateTime<Utc>>,
        Option<DateTime<Utc>>,
        Option<String>,
        Uuid,
        bool,
    );
    let l: Option<L> = sqlx::query_as(&format!(
        "SELECT i.contact_email, o.titre, d.id, d.debut, d.fin, d.lieu, i.eleve_id, {AUTEUR_AUTORISE}
           FROM ent_part_inscription i
           JOIN ent_part_offre o ON o.etablissement_id = i.etablissement_id AND o.id = i.offre_id
           LEFT JOIN ent_part_date d ON d.etablissement_id = i.etablissement_id AND d.id = i.creneau_id
                AND NOT d.annule
          WHERE i.etablissement_id = $1 AND i.id = $2"
    ))
    .bind(etab)
    .bind(inscription)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((email, titre, date, debut, fin, lieu, eleve, autorise)) = l else {
        return Ok(());
    };
    if !autorise || email.is_empty() {
        crate::periscolaire_suites::prevenir_familles_tx(
            conn,
            etab,
            &[eleve],
            Uuid::new_v4(),
            "partenariat.inscription",
            &titre,
            message,
        )
        .await?;
        return Ok(());
    }
    let mut corps = format!("Bonjour,\n\n{message}\n\n{titre}");
    let ics = match (date, debut, fin) {
        (Some(id), Some(d), Some(f)) => {
            let lieu = lieu.unwrap_or_default();
            corps += &format!("\nCréneau : {} {lieu}", date_fr(d));
            Some(invitation_ics(id, d, f, &titre, &lieu))
        }
        _ => None,
    };
    corps += "\n\nLe suivi est dans votre espace famille, rubrique Partenariats.";
    sqlx::query(
        "INSERT INTO ent_accueil_public_envoi (id, etablissement_id, destinataire, sujet, corps, ics,
                part_inscription_id) VALUES ($1,$2,$3,$4,$5,$6,$7)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(email)
    .bind(format!("{titre} : votre inscription"))
    .bind(corps)
    .bind(ics)
    .bind(inscription)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

async fn prevenir_equipe(
    conn: &mut PgConnection,
    etab: Uuid,
    offre: &Offre,
    message: &str,
) -> Result<(), EntDbError> {
    for d in &offre.destinataires {
        mettre_en_file(
            conn,
            etab,
            Message {
                destinataire: d,
                sujet: &format!("Partenariat : {}", offre.titre),
                corps: message.to_string(),
                ics: None,
            },
        )
        .await?;
    }
    Ok(())
}

fn date_fr(t: DateTime<Utc>) -> String {
    crate::assiduite::heure_paris(t)
        .format("%d/%m/%Y à %H:%M")
        .to_string()
}

fn controler(b: &PartOffreBody) -> Result<PartOffreBody, EntDbError> {
    let mut s = b.clone();
    let long = |t: &str, max, quoi| texte(&t.replace('\r', ""), max, quoi);
    s.titre = long(&b.titre, 160, "titre trop long")?;
    if s.titre.is_empty() {
        return Err(invalide("titre requis"));
    }
    s.partenaire = long(&b.partenaire, 160, "nom du partenaire trop long")?;
    s.resume = long(&b.resume, 400, "résumé trop long")?;
    s.description = long(&b.description, 6000, "description trop longue")?;
    s.categorie = long(&b.categorie, 60, "catégorie trop longue")?;
    s.tarif = long(&b.tarif, 600, "tarif trop long")?;
    s.contact = long(&b.contact, 400, "contact trop long")?;
    s.engagement = long(&b.engagement, 1200, "engagement trop long")?;
    if b.niveaux.len() > 30 || b.questions.len() > QUESTIONS_MAX {
        return Err(invalide(
            "trop de niveaux ou de questions (dix questions au plus)",
        ));
    }
    s.niveaux = b
        .niveaux
        .iter()
        .map(|n| long(n, 30, "niveau trop long"))
        .collect::<Result<_, _>>()?;
    s.niveaux.retain(|n| !n.is_empty());
    s.questions = b
        .questions
        .iter()
        .map(|q| long(q, 200, "question trop longue"))
        .collect::<Result<_, _>>()?;
    s.questions.retain(|q| !q.is_empty());
    if s.places_max.is_some_and(|m| m < 1) {
        return Err(invalide("nombre de places : au moins une"));
    }
    if matches!((s.ouverture_le, s.cloture_le), (Some(o), Some(c)) if c <= o) {
        return Err(invalide("la clôture doit suivre l'ouverture"));
    }
    s.destinataires = destinataires(&b.destinataires)?;
    Ok(s)
}

fn nouveau_slug(titre: &str, id: Uuid) -> String {
    let base: String = ent_types::evaluations_v6::normaliser(titre)
        .split_whitespace()
        .filter(|m| m.chars().all(|c| c.is_ascii_alphanumeric()))
        .take(6)
        .collect::<Vec<_>>()
        .join("-");
    let suffixe = &id.simple().to_string()[..8];
    if base.is_empty() {
        suffixe.to_string()
    } else {
        format!("{base}-{suffixe}")
    }
}

impl PgEnt {
    async fn part_exiger(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<(), EntDbError> {
        self.ins_exiger(etab, actor, role, Action::PeriscolaireGerer)
            .await
    }

    // -- Public ----------------------------------------------------------------

    pub async fn part_publiques(&self, etab: Uuid) -> Result<Vec<PartPubliqueDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<Offre> = sqlx::query_as(&format!(
            "{SELECTION} AND o.statut = 'publie' AND o.catalogue_public ORDER BY o.categorie, o.titre"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await?;
        Ok(l.iter().map(|o| o.publique(Vec::new())).collect())
    }

    pub async fn part_publique(
        &self,
        etab: Uuid,
        slug: &str,
    ) -> Result<PartPubliqueDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let o: Offre = sqlx::query_as(&format!(
            "{SELECTION} AND o.slug = $2 AND o.statut = 'publie' AND o.catalogue_public"
        ))
        .bind(etab)
        .bind(slug)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let mut dates = dates_tx(&mut tx, etab, o.id).await?;
        dates.retain(|d| !d.annule);
        // Le public ne voit pas le nombre d'inscrits par créneau.
        for d in &mut dates {
            d.pris = 0;
            d.places = None;
        }
        commit(tx).await?;
        Ok(o.publique(dates))
    }

    // -- Famille ---------------------------------------------------------------

    /// Enfants du compte pour les offres, règle du périscolaire (D-342) : rubrique « activités » ouverte, aucune
    /// interdiction en cours et autorité parentale. (identifiant, prénom).
    async fn part_enfants(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<(Uuid, String)>, EntDbError> {
        if ent_auth::Role::parse(role) != Some(ent_auth::Role::Parent) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT DISTINCT e.id, e.prenom FROM ent_eleve_lien_rubrique r
               JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id
              WHERE r.rubrique = 'activites' AND NOT r.restreint AND r.autorite_parentale
                AND r.etablissement_id = $1 AND r.user_id = $2
              ORDER BY e.prenom, e.id",
        )
        .bind(etab)
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await?;
        Ok(l)
    }

    /// Offres ouvertes aux enfants du compte et suivi de leurs inscriptions.
    pub async fn part_famille(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<PartFamilleDto, EntDbError> {
        let enfants = self.part_enfants(etab, actor, role).await?;
        let ids: Vec<Uuid> = enfants.iter().map(|e| e.0).collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<Ligne> = sqlx::query_as(&format!(
            "{INSCRIPTIONS} AND i.eleve_id = ANY($2) ORDER BY i.cree_le DESC"
        ))
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let inscriptions: Vec<PartInscriptionDto> = l
            .into_iter()
            .map(|l| {
                let autre = l.cree_par_user_id != actor;
                let mut d = l.dto();
                // Parents séparés : ce que l'autre a saisi (adresse, signature, réponses) ne se lit pas.
                if autre {
                    d.contact_email = String::new();
                    d.signature = String::new();
                    d.reponses = Vec::new();
                }
                // Sous restriction, la classe n'est pas dite ; elle ne sert à rien ici.
                d.classe = String::new();
                d
            })
            .collect();
        let mut niveaux = Vec::with_capacity(enfants.len());
        for (id, prenom) in &enfants {
            niveaux.push((*id, prenom.clone(), niveau_eleve(&mut tx, etab, *id).await?));
        }
        let publiees: Vec<Offre> = sqlx::query_as(&format!(
            "{SELECTION} AND o.statut = 'publie' ORDER BY o.categorie, o.titre"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut offres = Vec::new();
        for o in publiees {
            let vises: Vec<PartEnfantDto> = niveaux
                .iter()
                .filter(|(_, _, n)| o.niveaux.is_empty() || o.niveaux.contains(n))
                .filter(|(id, _, _)| {
                    !inscriptions
                        .iter()
                        .any(|i| i.offre_id == o.id && i.eleve_id == *id && i.statut != "annulee")
                })
                .map(|(id, prenom, niveau)| PartEnfantDto {
                    eleve_id: *id,
                    prenom: prenom.clone(),
                    niveau: niveau.clone(),
                })
                .collect();
            let concerne = !vises.is_empty() || inscriptions.iter().any(|i| i.offre_id == o.id);
            if !concerne {
                continue;
            }
            let dates = dates_tx(&mut tx, etab, o.id).await?;
            offres.push(PartOffreFamilleDto {
                offre: o.publique(dates),
                enfants: vises,
            });
        }
        commit(tx).await?;
        Ok(PartFamilleDto {
            offres,
            inscriptions,
        })
    }

    pub async fn part_inscrire_famille(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        offre: Uuid,
        b: &PartInscrireBody,
    ) -> Result<Uuid, EntDbError> {
        let enfants = self.part_enfants(etab, actor, role).await?;
        if !enfants.iter().any(|e| e.0 == b.eleve_id) {
            return Err(introuvable());
        }
        let email = normaliser_email(&b.contact_email)?;
        let signature = texte(&b.signature, 160, "signature trop longue")?;
        self.part_limiter(actor).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrouiller(&mut tx, offre).await?;
        let o = offre_tx(&mut tx, etab, offre).await?;
        if !o.ouverte(Utc::now()) {
            return Err(conflit("les inscriptions ne sont pas ouvertes"));
        }
        if !o.niveaux.is_empty() {
            let niveau = niveau_eleve(&mut tx, etab, b.eleve_id).await?;
            if !o.niveaux.contains(&niveau) {
                return Err(invalide(
                    "cette offre ne concerne pas le niveau de cet enfant",
                ));
            }
        }
        if o.places_restantes() == Some(0) {
            return Err(conflit("il ne reste plus de place"));
        }
        if b.reponses.len() != o.questions.len() {
            return Err(invalide("répondez à toutes les questions"));
        }
        let mut reponses = Vec::with_capacity(b.reponses.len());
        for r in &b.reponses {
            let r = texte(&r.replace('\r', ""), 1000, "réponse trop longue")?;
            if r.is_empty() {
                return Err(invalide("répondez à toutes les questions"));
            }
            reponses.push(r);
        }
        if !o.engagement.is_empty() && !b.engagement_accepte {
            return Err(invalide("l'engagement doit être accepté"));
        }
        if o.signature_requise && signature.is_empty() {
            return Err(invalide("signature requise : écrivez vos prénom et nom"));
        }
        if let Some(c) = b.creneau_id {
            creneau_libre(&mut tx, etab, offre, c, None, true).await?;
        } else {
            let a_choisir = creneau_a_choisir(&mut tx, etab, offre).await?;
            if a_choisir {
                return Err(invalide("choisissez un créneau"));
            }
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_part_inscription (id, etablissement_id, offre_id, eleve_id, creneau_id, reponses,
                    engagement_le, signature, contact_email, cree_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6, CASE WHEN $7 THEN now() END, $8,$9,$10)",
        )
        .bind(id)
        .bind(etab)
        .bind(offre)
        .bind(b.eleve_id)
        .bind(b.creneau_id)
        .bind(&reponses)
        .bind(!o.engagement.is_empty())
        .bind(&signature)
        .bind(&email)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if matches!(&e, sqlx::Error::Database(d) if d.is_unique_violation()) {
                conflit("cet enfant est déjà inscrit à cette offre")
            } else {
                db(e)
            }
        })?;
        prevenir(
            &mut tx,
            etab,
            id,
            "Votre demande d'inscription est bien reçue.",
        )
        .await?;
        prevenir_equipe(
            &mut tx,
            etab,
            &o,
            "Une nouvelle inscription attend votre validation.",
        )
        .await?;
        commit(tx).await?;
        Ok(id)
    }

    /// Chaque geste de famille envoie des courriels : limite par compte, avant toute transaction.
    async fn part_limiter(&self, actor: Uuid) -> Result<(), EntDbError> {
        let decision = self
            .limiteur_debit()
            .verifier(
                "partenariats.famille",
                "user",
                &actor.to_string(),
                QUOTA_FAMILLE,
            )
            .await;
        if decision.est_limite() {
            return Err(conflit("trop de changements : réessayez plus tard"));
        }
        Ok(())
    }

    /// Inscription d'un enfant du compte, ou « introuvable ».
    async fn part_la_mienne(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        inscription: Uuid,
    ) -> Result<Uuid, EntDbError> {
        let ids: Vec<Uuid> = self
            .part_enfants(etab, actor, role)
            .await?
            .iter()
            .map(|e| e.0)
            .collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let offre: Option<Uuid> = sqlx::query_scalar(
            "SELECT offre_id FROM ent_part_inscription
              WHERE etablissement_id = $1 AND id = $2 AND eleve_id = ANY($3)",
        )
        .bind(etab)
        .bind(inscription)
        .bind(&ids)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await?;
        offre.ok_or_else(introuvable)
    }

    pub async fn part_annuler_famille(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        inscription: Uuid,
    ) -> Result<(), EntDbError> {
        let offre = self.part_la_mienne(etab, actor, role, inscription).await?;
        self.part_limiter(actor).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrouiller(&mut tx, offre).await?;
        let o = offre_tx(&mut tx, etab, offre).await?;
        let n = sqlx::query(
            "UPDATE ent_part_inscription SET statut = 'annulee', creneau_id = NULL, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND statut IN ('soumise', 'validee')",
        )
        .bind(etab)
        .bind(inscription)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("cette inscription n'est plus active"));
        }
        prevenir(&mut tx, etab, inscription, "Votre inscription est annulée.").await?;
        prevenir_equipe(&mut tx, etab, &o, "Une famille a annulé une inscription.").await?;
        commit(tx).await
    }

    /// La famille choisit ou change de créneau tant que les inscriptions sont ouvertes.
    pub async fn part_creneau_famille(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        inscription: Uuid,
        creneau: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        let offre = self.part_la_mienne(etab, actor, role, inscription).await?;
        self.part_limiter(actor).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrouiller(&mut tx, offre).await?;
        if !offre_tx(&mut tx, etab, offre).await?.ouverte(Utc::now()) {
            return Err(conflit("le délai pour changer de créneau est passé"));
        }
        if let Some(c) = creneau {
            creneau_libre(&mut tx, etab, offre, c, Some(inscription), true).await?;
        } else if creneau_a_choisir(&mut tx, etab, offre).await? {
            return Err(invalide("choisissez un créneau"));
        }
        // Même créneau redemandé : ni écriture ni courriel.
        let inchange: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_part_inscription
              WHERE etablissement_id = $1 AND id = $2 AND statut IN ('soumise', 'validee')
                AND creneau_id IS NOT DISTINCT FROM $3)",
        )
        .bind(etab)
        .bind(inscription)
        .bind(creneau)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if inchange {
            return commit(tx).await;
        }
        let n = sqlx::query(
            "UPDATE ent_part_inscription SET creneau_id = $3, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND statut IN ('soumise', 'validee')",
        )
        .bind(etab)
        .bind(inscription)
        .bind(creneau)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("cette inscription n'est plus active"));
        }
        prevenir(&mut tx, etab, inscription, "Votre créneau est mis à jour.").await?;
        commit(tx).await
    }

    // -- Équipe ----------------------------------------------------------------

    pub async fn part_liste(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<PartOffreDto>, EntDbError> {
        self.part_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<Offre> = sqlx::query_as(&format!(
            "{SELECTION} ORDER BY (o.statut = 'archive'), o.titre"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await?;
        Ok(l.iter().map(Offre::dto).collect())
    }

    pub async fn part_creer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PartOffreBody,
    ) -> Result<Uuid, EntDbError> {
        self.part_exiger(etab, actor, role).await?;
        let s = controler(b)?;
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_part_offre (id, etablissement_id, slug, titre, cree_par_user_id)
             VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(id)
        .bind(etab)
        .bind(nouveau_slug(&s.titre, id))
        .bind(&s.titre)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        ecrire_fiche(&mut tx, etab, id, &s).await?;
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "part_creer",
            "Offre partenaire créée",
        )
        .await?;
        commit(tx).await?;
        Ok(id)
    }

    pub async fn part_modifier(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &PartOffreBody,
    ) -> Result<(), EntDbError> {
        self.part_exiger(etab, actor, role).await?;
        let s = controler(b)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrouiller(&mut tx, id).await?;
        let avant = offre_tx(&mut tx, etab, id).await?;
        // Les réponses déjà données sont rangées dans l'ordre des questions.
        if avant.questions != s.questions && avant.inscrits > 0 {
            return Err(conflit(
                "des familles ont déjà répondu : les questions ne changent plus",
            ));
        }
        ecrire_fiche(&mut tx, etab, id, &s).await?;
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "part_modifier",
            "Offre partenaire modifiée",
        )
        .await?;
        commit(tx).await
    }

    pub async fn part_statut(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        statut: &str,
    ) -> Result<(), EntDbError> {
        self.part_exiger(etab, actor, role).await?;
        if !matches!(statut, "brouillon" | "publie" | "archive") {
            return Err(invalide("statut inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_part_offre SET statut = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(statut)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "part_statut",
            "Publication d'une offre changée",
        )
        .await?;
        commit(tx).await
    }

    /// Une offre sans aucune inscription s'efface ; les autres s'archivent.
    pub async fn part_supprimer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.part_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrouiller(&mut tx, id).await?;
        let inscriptions: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_part_inscription WHERE etablissement_id = $1 AND offre_id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if inscriptions > 0 {
            return Err(conflit("des inscriptions existent : archivez l'offre"));
        }
        let n = sqlx::query("DELETE FROM ent_part_offre WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "part_supprimer",
            "Offre partenaire supprimée",
        )
        .await?;
        commit(tx).await
    }

    pub async fn part_detail(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<PartDetailDto, EntDbError> {
        self.part_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let offre = offre_tx(&mut tx, etab, id).await?.dto();
        let dates = dates_tx(&mut tx, etab, id).await?;
        let mut inscriptions = inscriptions_offre(&mut tx, etab, id).await?;
        let classes: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT classe FROM ent_eleve
              WHERE etablissement_id = $1 AND status = 'actif' AND coalesce(classe, '') <> '' ORDER BY classe",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let niveaux: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT niveau FROM ent_classe
              WHERE etablissement_id = $1 AND coalesce(niveau, '') <> '' ORDER BY niveau",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await?;
        // Un élève protégé n'est pas nommé à un tiers : on dit seulement combien ne sont pas affichés.
        let ids: Vec<Uuid> = inscriptions.iter().map(|i| i.eleve_id).collect();
        let caches = self.eleves_caches_au_tiers(etab, actor, role, &ids).await?;
        let avant = inscriptions.len();
        inscriptions.retain(|i| !caches.contains(&i.eleve_id));
        let masques = (avant - inscriptions.len()) as i64;
        Ok(PartDetailDto {
            masques,
            offre,
            dates,
            inscriptions,
            classes,
            niveaux,
        })
    }

    pub async fn part_ajouter_date(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        offre: Uuid,
        b: &PartDateBody,
    ) -> Result<Uuid, EntDbError> {
        self.part_exiger(etab, actor, role).await?;
        if !matches!(b.nature.as_str(), "reunion" | "creneau") {
            return Err(invalide("nature de date inconnue"));
        }
        if b.fin <= b.debut {
            return Err(invalide("la fin doit suivre le début"));
        }
        if b.places.is_some_and(|p| p < 1) {
            return Err(invalide("nombre de places : au moins une"));
        }
        let titre = texte(&b.titre, 160, "titre trop long")?;
        let lieu = texte(&b.lieu, 200, "lieu trop long")?;
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        offre_tx(&mut tx, etab, offre).await?;
        sqlx::query(
            "INSERT INTO ent_part_date (id, etablissement_id, offre_id, nature, titre, debut, fin, lieu, places)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(offre)
        .bind(&b.nature)
        .bind(titre)
        .bind(b.debut)
        .bind(b.fin)
        .bind(lieu)
        .bind(b.places)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "part_date",
            "Date ajoutée à une offre",
        )
        .await?;
        commit(tx).await?;
        Ok(id)
    }

    /// Annule une réunion ou un créneau ; les familles placées sont prévenues et leur créneau libéré.
    pub async fn part_annuler_date(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        date: Uuid,
    ) -> Result<(), EntDbError> {
        self.part_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let offre: Uuid = sqlx::query_scalar(
            "UPDATE ent_part_date SET annule = TRUE
              WHERE etablissement_id = $1 AND id = $2 AND NOT annule RETURNING offre_id",
        )
        .bind(etab)
        .bind(date)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        verrouiller(&mut tx, offre).await?;
        let places: Vec<Uuid> = sqlx::query_scalar(
            "UPDATE ent_part_inscription SET creneau_id = NULL, modifie_le = now()
              WHERE etablissement_id = $1 AND creneau_id = $2 AND statut IN ('soumise', 'validee') RETURNING id",
        )
        .bind(etab)
        .bind(date)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for i in places {
            prevenir(
                &mut tx,
                etab,
                i,
                "Le créneau prévu est annulé. Choisissez-en un autre dans votre espace famille.",
            )
            .await?;
        }
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "part_date_annuler",
            "Date d'une offre annulée",
        )
        .await?;
        commit(tx).await
    }

    /// Inscrit d'un coup des élèves (classes entières ou élèves choisis), déjà validés ; sans doublon.
    pub async fn part_inscrire_lot(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        offre: Uuid,
        b: &PartLotBody,
    ) -> Result<u64, EntDbError> {
        self.part_exiger(etab, actor, role).await?;
        // Les élèves protégés cachés à cet agent ne sont pas inscrits par lot : la saisie reviendrait à les révéler.
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let choisis: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND (classe = ANY($2) OR id = ANY($3))",
        )
        .bind(etab)
        .bind(&b.classes)
        .bind(&b.eleves)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await?;
        let caches: Vec<Uuid> = self
            .eleves_caches_au_tiers(etab, actor, role, &choisis)
            .await?
            .into_iter()
            .collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrouiller(&mut tx, offre).await?;
        let o = offre_tx(&mut tx, etab, offre).await?;
        let eleves: Vec<Uuid> = sqlx::query_scalar(
            "SELECT e.id FROM ent_eleve e
              WHERE e.etablissement_id = $1 AND e.status = 'actif' AND (e.classe = ANY($3) OR e.id = ANY($4))
                AND NOT (e.id = ANY($5))
                AND NOT EXISTS (SELECT 1 FROM ent_part_inscription i WHERE i.etablissement_id = $1
                    AND i.offre_id = $2 AND i.eleve_id = e.id AND i.statut <> 'annulee')",
        )
        .bind(etab)
        .bind(offre)
        .bind(&b.classes)
        .bind(&b.eleves)
        .bind(&caches)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let n = eleves.len() as i64;
        if n > LOT_MAX {
            return Err(invalide("deux cents élèves au plus à la fois"));
        }
        if o.places_restantes().is_some_and(|r| n > r) {
            return Err(conflit("il ne reste pas assez de places"));
        }
        for e in &eleves {
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_part_inscription (id, etablissement_id, offre_id, eleve_id, statut,
                        cree_par_user_id) VALUES ($1, $2, $3, $4, 'validee', $5)",
            )
            .bind(id)
            .bind(etab)
            .bind(offre)
            .bind(e)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            // Pas d'adresse saisie : les responsables sont prévenus dans l'application, avec les exclusions du
            // périscolaire (interdiction, rubrique fermée).
            crate::periscolaire_suites::prevenir_familles_tx(
                &mut tx,
                etab,
                &[*e],
                id,
                "partenariat.inscription",
                "Inscription à une offre partenaire",
                &format!("Votre enfant est inscrit à « {} ».", o.titre),
            )
            .await?;
        }
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "part_lot",
            "Élèves inscrits à une offre",
        )
        .await?;
        commit(tx).await?;
        Ok(eleves.len() as u64)
    }

    /// Valider, refuser, annuler, suivre le paiement, placer sur un créneau, laisser un mot.
    pub async fn part_decider(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        inscription: Uuid,
        b: &PartDecisionBody,
    ) -> Result<(), EntDbError> {
        self.part_exiger(etab, actor, role).await?;
        if b.statut
            .as_deref()
            .is_some_and(|s| !matches!(s, "soumise" | "validee" | "refusee" | "annulee"))
            || b.paiement
                .as_deref()
                .is_some_and(|p| !matches!(p, "attente" | "regle" | "exonere" | "rembourse"))
        {
            return Err(invalide("valeur inconnue"));
        }
        let note = b
            .note
            .as_deref()
            .map(|n| texte(&n.replace('\r', ""), 600, "note trop longue"))
            .transpose()?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve: Uuid = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_part_inscription WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(inscription)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        commit(tx).await?;
        if !self
            .eleves_caches_au_tiers(etab, actor, role, &[eleve])
            .await?
            .is_empty()
        {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let offre: Uuid = sqlx::query_scalar(
            "SELECT offre_id FROM ent_part_inscription WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(inscription)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        verrouiller(&mut tx, offre).await?;
        // Statut et créneau se lisent sous le verrou : deux décisions simultanées ne dépassent pas les places.
        let (avant, creneau): (String, Option<Uuid>) = sqlx::query_as(
            "SELECT statut, creneau_id FROM ent_part_inscription WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(inscription)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let o = offre_tx(&mut tx, etab, offre).await?;
        let apres = b.statut.clone().unwrap_or_else(|| avant.clone());
        let actif = |s: &str| matches!(s, "soumise" | "validee");
        if actif(&apres) && !actif(&avant) && o.places_restantes() == Some(0) {
            return Err(conflit("il ne reste plus de place"));
        }
        let nouveau_creneau = if actif(&apres) {
            b.creneau_id.or(creneau)
        } else {
            None
        };
        if let Some(c) = nouveau_creneau.filter(|c| Some(*c) != creneau || !actif(&avant)) {
            creneau_libre(&mut tx, etab, offre, c, Some(inscription), false).await?;
        }
        sqlx::query(
            "UPDATE ent_part_inscription SET statut = $3, paiement = coalesce($4, paiement), creneau_id = $5,
                    note = coalesce($6, note), modifie_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(inscription)
        .bind(&apres)
        .bind(&b.paiement)
        .bind(nouveau_creneau)
        .bind(&note)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if matches!(&e, sqlx::Error::Database(d) if d.is_unique_violation()) {
                conflit("cet élève a déjà une autre inscription à cette offre")
            } else {
                db(e)
            }
        })?;
        let message = if apres != avant {
            match apres.as_str() {
                "validee" => Some("Votre inscription est validée."),
                "refusee" => Some("Votre inscription n'est pas retenue."),
                "annulee" => Some("Votre inscription est annulée."),
                _ => None,
            }
        } else if nouveau_creneau != creneau {
            Some("Un créneau vous est attribué ou modifié.")
        } else {
            None
        };
        if let Some(m) = message {
            prevenir(&mut tx, etab, inscription, m).await?;
        }
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "part_decider",
            "Inscription à une offre mise à jour",
        )
        .await?;
        commit(tx).await
    }

    pub async fn part_export(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<String, EntDbError> {
        let d = self.part_detail(etab, actor, role, id).await?;
        let mut entete = vec![
            "Élève",
            "Classe",
            "Statut",
            "Paiement",
            "Créneau",
            "Adresse",
            "Signature",
            "Note",
        ];
        entete.extend(d.offre.fiche.questions.iter().map(String::as_str));
        let mut s = ligne_csv(&entete);
        for i in &d.inscriptions {
            let creneau = i
                .creneau_id
                .and_then(|c| d.dates.iter().find(|x| x.id == c))
                .map(|x| date_fr(x.debut))
                .unwrap_or_default();
            let mut l = vec![
                i.eleve.as_str(),
                i.classe.as_str(),
                i.statut.as_str(),
                i.paiement.as_str(),
                creneau.as_str(),
                i.contact_email.as_str(),
                i.signature.as_str(),
                i.note.as_str(),
            ];
            l.extend(i.reponses.iter().map(String::as_str));
            s += &ligne_csv(&l);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "part_export",
            "Export CSV d'une offre",
        )
        .await?;
        commit(tx).await?;
        Ok(s)
    }
}

async fn ecrire_fiche(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    s: &PartOffreBody,
) -> Result<(), EntDbError> {
    sqlx::query(
        "UPDATE ent_part_offre SET titre = $3, partenaire = $4, resume = $5, description = $6, categorie = $7,
                niveaux = $8, tarif = $9, contact = $10, engagement = $11, signature_requise = $12, questions = $13,
                places_max = $14, ouverture_le = $15, cloture_le = $16, inscription_en_ligne = $17,
                catalogue_public = $18, destinataires = $19
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .bind(&s.titre)
    .bind(&s.partenaire)
    .bind(&s.resume)
    .bind(&s.description)
    .bind(&s.categorie)
    .bind(&s.niveaux)
    .bind(&s.tarif)
    .bind(&s.contact)
    .bind(&s.engagement)
    .bind(s.signature_requise)
    .bind(&s.questions)
    .bind(s.places_max)
    .bind(s.ouverture_le)
    .bind(s.cloture_le)
    .bind(s.inscription_en_ligne)
    .bind(s.catalogue_public)
    .bind(&s.destinataires)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}
