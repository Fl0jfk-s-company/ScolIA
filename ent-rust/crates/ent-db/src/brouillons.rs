//! Socle 30 (assistant IA), lot CH3a : dépôt des brouillons d'action (migration 2602). Domaine : `domain_eleve::brouillon`.
//!
//! - **Création** : le brouillon, ses paramètres résolus, ses éléments et l'événement de création s'écrivent dans une seule transaction.
//!   L'empreinte est calculée ici par la fonction du domaine ; les textes de contenu sont scellés (champs chiffrés, échec fermé sans clé).
//! - **Lecture** : seuls l'auteur, le destinataire (personne) et les agents ayant une mission **active** du type visé lisent un brouillon.
//!   Tout autre accès rend « introuvable » (jamais « interdit » : on ne révèle pas l'existence).
//! - **Transitions** : une seule porte, `brouillon_appliquer`, qui passe par la table du domaine, verrouille la ligne et écrit l'événement.
//!   Un brouillon dont le délai est dépassé ne se confirme pas : il passe `expire` et la confirmation est refusée.
//! - **Expiration en masse** : `brouillon_expirer_echus`. **Effacement** du contenu jamais confirmé : `brouillon_purger`. **Restauration** : neutralisation déclarée au registre des données (E9).
//!
//! Ce lot n'a ni route ni écran (CH3b) : aucune action `ia.*`, aucune exécution de commande ici.

use crate::champs_chiffres::ChampsSensibles;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::brouillon::{self, Etat, Evenement, Parametre, Valeur};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::internat_nuit::db;
use crate::sante_s1::refus;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

const T_ACTION: &str = "ent_brouillon_action";
const T_PARAMETRE: &str = "ent_brouillon_parametre";
const T_ELEMENT: &str = "ent_brouillon_element";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrigineBrouillon {
    Assistant,
    Palette,
    Regle,
    Controle,
}

impl OrigineBrouillon {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Assistant => "assistant",
            Self::Palette => "palette",
            Self::Regle => "regle",
            Self::Controle => "controle",
        }
    }
    fn depuis_code(c: &str) -> Option<Self> {
        [Self::Assistant, Self::Palette, Self::Regle, Self::Controle]
            .into_iter()
            .find(|o| o.code() == c)
    }
    const fn sans_auteur(self) -> bool {
        matches!(self, Self::Regle | Self::Controle)
    }
}

/// Destinataire d'un brouillon qui n'a pas d'auteur humain (règle, contrôle) : une personne, ou la file d'un type de mission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DestinataireBrouillon {
    Personne(Uuid),
    FileMission(Uuid),
}

#[derive(Debug, Clone)]
pub struct NouvelElement {
    pub objet_type: String,
    pub objet_id: Uuid,
    pub apercu_ligne: String,
}

#[derive(Debug, Clone)]
pub struct NouveauBrouillon {
    pub origine: OrigineBrouillon,
    pub commande_code: String,
    /// Obligatoire pour l'assistant et la palette ; absent pour une règle ou un contrôle.
    pub auteur_user_id: Option<Uuid>,
    /// Obligatoire pour une règle ou un contrôle ; absent sinon.
    pub destinataire: Option<DestinataireBrouillon>,
    pub regle_execution_id: Option<Uuid>,
    pub conversation_id: Option<Uuid>,
    pub niveau: String,
    pub apercu_texte: String,
    pub commentaire_ia: Option<String>,
    pub parametres: Vec<Parametre>,
    /// Éléments décochables, dans l'ordre d'affichage (le rang est celui de la position, à partir de 1) ; 50 au plus.
    pub elements: Vec<NouvelElement>,
    /// Condensé de l'état lu par la simulation, fourni par la commande du socle (entre dans l'empreinte).
    pub etat_simule: String,
    /// Validité en minutes ; 15 par défaut, 1 à 1 440.
    pub validite_minutes: Option<i64>,
    pub session_creation_id: Option<Uuid>,
}

#[derive(Debug, Clone)]
pub struct ElementVue {
    pub rang: i16,
    pub objet_type: String,
    pub objet_id: Uuid,
    pub retenu: bool,
    pub motif_ecart: Option<String>,
    pub apercu_ligne: String,
}

#[derive(Debug, Clone)]
pub struct BrouillonVue {
    pub id: Uuid,
    pub origine: OrigineBrouillon,
    pub commande_code: String,
    pub auteur_user_id: Option<Uuid>,
    pub destinataire: Option<DestinataireBrouillon>,
    pub niveau: String,
    pub empreinte: String,
    pub apercu_texte: String,
    pub commentaire_ia: Option<String>,
    pub etat: Etat,
    pub expire_le: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub parametres: Vec<Parametre>,
    pub elements: Vec<ElementVue>,
}

impl BrouillonVue {
    /// Vrai si l'état simulé **actuel** donne la même empreinte que celle figée à la création (re-vérification, CH3b).
    pub fn empreinte_inchangee(&self, etat_simule: &str) -> bool {
        brouillon::empreinte(&self.commande_code, &self.parametres, etat_simule) == self.empreinte
    }
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

fn code_valide(s: &str, max: usize) -> bool {
    let mut it = s.chars();
    matches!(it.next(), Some(c) if c.is_ascii_lowercase())
        && s.len() <= max
        && it.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn valider(nouveau: &NouveauBrouillon) -> Result<(), EntDbError> {
    let invalide = |m: &'static str| refus(RefusMetier::Invalide, m);
    let commande_ok = {
        let c = &nouveau.commande_code;
        c.len() >= 2
            && c.len() <= 80
            && c.split('.')
                .all(|seg| !seg.is_empty() && code_valide(seg, 80))
    };
    if !commande_ok {
        return Err(invalide("code de commande invalide"));
    }
    if !["N1", "N2", "N3"].contains(&nouveau.niveau.as_str()) {
        return Err(invalide("niveau de confirmation inconnu"));
    }
    match (
        nouveau.origine.sans_auteur(),
        nouveau.auteur_user_id,
        nouveau.destinataire,
    ) {
        (true, None, Some(_)) | (false, Some(_), None) => {}
        (false, Some(_), Some(_)) => {} // l'assistant ou la palette peut viser une file : l'auteur reste celui qui a préparé
        _ => {
            return Err(invalide(
                "auteur et destinataire incohérents avec l'origine",
            ))
        }
    }
    if nouveau.regle_execution_id.is_some() && nouveau.origine != OrigineBrouillon::Regle {
        return Err(invalide("exécution de règle sans origine règle"));
    }
    if nouveau.apercu_texte.trim().is_empty() || nouveau.apercu_texte.chars().count() > 4000 {
        return Err(invalide("aperçu vide ou trop long"));
    }
    if nouveau
        .commentaire_ia
        .as_deref()
        .is_some_and(|c| c.chars().count() > 2000)
    {
        return Err(invalide("commentaire trop long"));
    }
    if nouveau.elements.len() > brouillon::ELEMENTS_MAX {
        return Err(invalide("plus de 50 éléments dans un lot"));
    }
    for e in &nouveau.elements {
        if !code_valide(&e.objet_type, 60)
            || e.objet_type.len() < 2
            || e.apercu_ligne.trim().is_empty()
            || e.apercu_ligne.chars().count() > 500
        {
            return Err(invalide("élément de lot invalide"));
        }
    }
    if nouveau
        .validite_minutes
        .is_some_and(|m| !(1..=1440).contains(&m))
    {
        return Err(invalide("validité hors limites"));
    }
    brouillon::verifier_parametres(&nouveau.parametres)
        .map_err(|_| invalide("paramètre invalide"))?;
    Ok(())
}

/// Colonnes de valeur d'un paramètre : (uuid, date, instant, entier, décimal en texte, texte court, code, booléen).
#[derive(Default)]
struct Colonnes {
    uuid: Option<Uuid>,
    date: Option<NaiveDate>,
    instant: Option<DateTime<Utc>>,
    entier: Option<i64>,
    decimal: Option<String>,
    texte_scelle: Option<String>,
    code: Option<String>,
    booleen: Option<bool>,
}

fn colonnes(v: &Valeur, id: Uuid, champs: &ChampsSensibles) -> Result<Colonnes, EntDbError> {
    let mut c = Colonnes::default();
    match v {
        Valeur::Uuid(x) => c.uuid = Some(*x),
        Valeur::Date(x) => c.date = Some(*x),
        Valeur::Instant(x) => c.instant = Some(*x),
        Valeur::Entier(x) => c.entier = Some(*x),
        Valeur::Decimal(x) => c.decimal = Some(brouillon::normaliser_decimal(x)),
        Valeur::TexteCourt(x) => {
            c.texte_scelle = Some(champs.sceller(T_PARAMETRE, "valeur_texte_scelle", id, x)?)
        }
        Valeur::Code(x) => c.code = Some(x.clone()),
        Valeur::Booleen(x) => c.booleen = Some(*x),
    }
    Ok(c)
}

fn valeur_depuis(
    type_code: &str,
    r: &sqlx::postgres::PgRow,
    id: Uuid,
    champs: &ChampsSensibles,
) -> Result<Valeur, EntDbError> {
    let manque = || EntDbError::SaisieInvalide("paramètre de brouillon illisible");
    Ok(match type_code {
        "uuid" => Valeur::Uuid(r.get::<Option<Uuid>, _>("valeur_uuid").ok_or_else(manque)?),
        "date" => Valeur::Date(
            r.get::<Option<NaiveDate>, _>("valeur_date")
                .ok_or_else(manque)?,
        ),
        "instant" => Valeur::Instant(
            r.get::<Option<DateTime<Utc>>, _>("valeur_instant")
                .ok_or_else(manque)?,
        ),
        "entier" => Valeur::Entier(
            r.get::<Option<i64>, _>("valeur_entier")
                .ok_or_else(manque)?,
        ),
        "decimal" => Valeur::Decimal(brouillon::normaliser_decimal(
            &r.get::<Option<String>, _>("valeur_decimal_txt")
                .ok_or_else(manque)?,
        )),
        "texte_court" => {
            let stocke: String = r
                .get::<Option<String>, _>("valeur_texte_scelle")
                .ok_or_else(manque)?;
            Valeur::TexteCourt(champs.ouvrir(T_PARAMETRE, "valeur_texte_scelle", id, &stocke)?)
        }
        "code" => Valeur::Code(
            r.get::<Option<String>, _>("valeur_code")
                .ok_or_else(manque)?,
        ),
        "booleen" => Valeur::Booleen(
            r.get::<Option<bool>, _>("valeur_booleen")
                .ok_or_else(manque)?,
        ),
        _ => return Err(manque()),
    })
}

/// Clause de visibilité (paramètres : `$1` établissement, `$2` acteur) : auteur, destinataire personne, ou mission active du type visé.
const VISIBLE_PAR_ACTEUR: &str = "(b.auteur_user_id = $2 OR b.destinataire_user_id = $2
        OR (b.destinataire_mission_type_id IS NOT NULL AND EXISTS (
              SELECT 1 FROM ent_personne p
                JOIN ent_agent ag ON ag.etablissement_id = p.etablissement_id AND ag.personne_id = p.id
                JOIN ent_mission m ON m.etablissement_id = ag.etablissement_id AND m.agent_id = ag.id
               WHERE p.etablissement_id = b.etablissement_id AND p.user_id = $2
                 AND m.type_id = b.destinataire_mission_type_id AND m.annule_le IS NULL
                 AND m.du <= ent_aujourdhui() AND (m.au IS NULL OR m.au >= ent_aujourdhui()))))";

pub(crate) const COLONNES_ACTION: &str = "b.id, b.origine, b.commande_code, b.auteur_user_id, b.destinataire_user_id, b.destinataire_mission_type_id,
        b.niveau, b.empreinte, b.apercu_texte_scelle, b.commentaire_ia_scelle, b.etat, b.expire_le, b.created_at";

pub(crate) async fn charger(
    conn: &mut PgConnection,
    etab: Uuid,
    row: &sqlx::postgres::PgRow,
    champs: &ChampsSensibles,
) -> Result<BrouillonVue, EntDbError> {
    let id: Uuid = row.get("id");
    let origine: String = row.get("origine");
    let etat: String = row.get("etat");
    let destinataire = match (
        row.get::<Option<Uuid>, _>("destinataire_user_id"),
        row.get::<Option<Uuid>, _>("destinataire_mission_type_id"),
    ) {
        (Some(u), _) => Some(DestinataireBrouillon::Personne(u)),
        (None, Some(m)) => Some(DestinataireBrouillon::FileMission(m)),
        (None, None) => None,
    };
    let params = sqlx::query(
        "SELECT id, nom, type, valeur_uuid, valeur_date, valeur_instant, valeur_entier, valeur_decimal::text AS valeur_decimal_txt,
                valeur_texte_scelle, valeur_code, valeur_booleen
           FROM ent_brouillon_parametre WHERE etablissement_id = $1 AND brouillon_id = $2 ORDER BY nom",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut parametres = Vec::with_capacity(params.len());
    for p in &params {
        let pid: Uuid = p.get("id");
        let type_code: String = p.get("type");
        parametres.push(Parametre {
            nom: p.get("nom"),
            valeur: valeur_depuis(&type_code, p, pid, champs)?,
        });
    }
    let els = sqlx::query(
        "SELECT id, rang, objet_type, objet_id, retenu, motif_ecart, apercu_ligne_scelle
           FROM ent_brouillon_element WHERE etablissement_id = $1 AND brouillon_id = $2 ORDER BY rang",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut elements = Vec::with_capacity(els.len());
    for e in &els {
        let eid: Uuid = e.get("id");
        let stocke: String = e.get("apercu_ligne_scelle");
        elements.push(ElementVue {
            rang: e.get("rang"),
            objet_type: e.get("objet_type"),
            objet_id: e.get("objet_id"),
            retenu: e.get("retenu"),
            motif_ecart: e.get("motif_ecart"),
            apercu_ligne: champs.ouvrir(T_ELEMENT, "apercu_ligne_scelle", eid, &stocke)?,
        });
    }
    let apercu: String = row.get("apercu_texte_scelle");
    let commentaire: Option<String> = row.get("commentaire_ia_scelle");
    Ok(BrouillonVue {
        id,
        origine: OrigineBrouillon::depuis_code(&origine)
            .ok_or(EntDbError::SaisieInvalide("origine de brouillon inconnue"))?,
        commande_code: row.get("commande_code"),
        auteur_user_id: row.get("auteur_user_id"),
        destinataire,
        niveau: row.get("niveau"),
        empreinte: row.get("empreinte"),
        apercu_texte: champs.ouvrir(T_ACTION, "apercu_texte_scelle", id, &apercu)?,
        commentaire_ia: champs.ouvrir_opt(T_ACTION, "commentaire_ia_scelle", id, commentaire)?,
        etat: Etat::depuis_code(&etat)
            .ok_or(EntDbError::SaisieInvalide("état de brouillon inconnu"))?,
        expire_le: row.get("expire_le"),
        created_at: row.get("created_at"),
        parametres,
        elements,
    })
}

pub(crate) async fn ecrire_evenement(
    conn: &mut PgConnection,
    etab: Uuid,
    brouillon_id: Uuid,
    avant: Option<Etat>,
    apres: Etat,
    par: Option<Uuid>,
    motif: Option<&str>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_brouillon_evenement (etablissement_id, brouillon_id, etat_avant, etat_apres, par_user_id, motif)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(etab)
    .bind(brouillon_id)
    .bind(avant.map(Etat::code))
    .bind(apres.code())
    .bind(par)
    .bind(motif)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

impl PgEnt {
    /// Crée un brouillon `propose` (paramètres, éléments et événement de création dans la même transaction). Rend son identifiant.
    pub async fn brouillon_creer(
        &self,
        etab: Uuid,
        nouveau: NouveauBrouillon,
    ) -> Result<Uuid, EntDbError> {
        valider(&nouveau)?;
        let champs = ChampsSensibles::depuis_env();
        let id = Uuid::new_v4();
        let empreinte = brouillon::empreinte(
            &nouveau.commande_code,
            &nouveau.parametres,
            &nouveau.etat_simule,
        );
        let apercu = champs.sceller(T_ACTION, "apercu_texte_scelle", id, &nouveau.apercu_texte)?;
        let commentaire = champs.sceller_opt(
            T_ACTION,
            "commentaire_ia_scelle",
            id,
            nouveau.commentaire_ia.as_deref(),
        )?;
        let (dest_user, dest_mission) = match nouveau.destinataire {
            Some(DestinataireBrouillon::Personne(u)) => (Some(u), None),
            Some(DestinataireBrouillon::FileMission(m)) => (None, Some(m)),
            None => (None, None),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_brouillon_action
                (id, etablissement_id, origine, commande_code, auteur_user_id, destinataire_user_id, destinataire_mission_type_id,
                 regle_execution_id, conversation_id, niveau, empreinte, apercu_texte_scelle, commentaire_ia_scelle, expire_le,
                 session_creation_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, now() + make_interval(mins => $14::int), $15)",
        )
        .bind(id)
        .bind(etab)
        .bind(nouveau.origine.code())
        .bind(&nouveau.commande_code)
        .bind(nouveau.auteur_user_id)
        .bind(dest_user)
        .bind(dest_mission)
        .bind(nouveau.regle_execution_id)
        .bind(nouveau.conversation_id)
        .bind(&nouveau.niveau)
        .bind(&empreinte)
        .bind(&apercu)
        .bind(commentaire)
        .bind(nouveau.validite_minutes.unwrap_or(brouillon::VALIDITE_MINUTES) as i32)
        .bind(nouveau.session_creation_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for p in &nouveau.parametres {
            let pid = Uuid::new_v4();
            let c = colonnes(&p.valeur, pid, &champs)?;
            sqlx::query(
                "INSERT INTO ent_brouillon_parametre
                    (id, etablissement_id, brouillon_id, nom, type, valeur_uuid, valeur_date, valeur_instant, valeur_entier,
                     valeur_decimal, valeur_texte_scelle, valeur_code, valeur_booleen)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10::numeric, $11, $12, $13)",
            )
            .bind(pid)
            .bind(etab)
            .bind(id)
            .bind(&p.nom)
            .bind(p.valeur.type_code())
            .bind(c.uuid)
            .bind(c.date)
            .bind(c.instant)
            .bind(c.entier)
            .bind(c.decimal)
            .bind(c.texte_scelle)
            .bind(c.code)
            .bind(c.booleen)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        for (i, e) in nouveau.elements.iter().enumerate() {
            let eid = Uuid::new_v4();
            let ligne = champs.sceller(T_ELEMENT, "apercu_ligne_scelle", eid, &e.apercu_ligne)?;
            sqlx::query(
                "INSERT INTO ent_brouillon_element (id, etablissement_id, brouillon_id, rang, objet_type, objet_id, apercu_ligne_scelle)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(eid)
            .bind(etab)
            .bind(id)
            .bind((i + 1) as i16)
            .bind(&e.objet_type)
            .bind(e.objet_id)
            .bind(ligne)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        ecrire_evenement(
            &mut tx,
            etab,
            id,
            None,
            Etat::Propose,
            nouveau.auteur_user_id,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Lit un brouillon pour une personne : l'auteur, le destinataire, ou un agent ayant une mission active du type visé. Sinon `None`.
    pub async fn brouillon_lire_pour_acteur(
        &self,
        etab: Uuid,
        acteur: Uuid,
        id: Uuid,
    ) -> Result<Option<BrouillonVue>, EntDbError> {
        let champs = ChampsSensibles::depuis_env();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = format!("SELECT {COLONNES_ACTION} FROM ent_brouillon_action b WHERE b.etablissement_id = $1 AND b.id = $3 AND {VISIBLE_PAR_ACTEUR}");
        let row = sqlx::query(&sql)
            .bind(etab)
            .bind(acteur)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let vue = match row {
            Some(r) => Some(charger(&mut tx, etab, &r, &champs).await?),
            None => None,
        };
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    /// Applique un événement du domaine à un brouillon (une seule porte pour tout changement d'état).
    ///
    /// - `acteur = Some(u)` : la personne doit voir le brouillon (sinon « introuvable ») ;
    /// - `acteur = None` : le système, réservé à l'expiration (et l'expiration est refusée à une personne) ;
    /// - une transition hors de la table du domaine est refusée (409) et **n'écrit rien** ;
    /// - une confirmation après le délai n'aboutit pas : le brouillon passe `expire` (événement écrit) et la confirmation est refusée.
    pub async fn brouillon_appliquer(
        &self,
        etab: Uuid,
        acteur: Option<Uuid>,
        id: Uuid,
        evenement: Evenement,
        motif: Option<&str>,
    ) -> Result<Etat, EntDbError> {
        // Le délai est l'affaire du système seul (la personne abandonne, elle n'« expire » pas un brouillon) ; tout autre événement
        // vient d'une personne.
        if acteur.is_none() != (evenement == Evenement::Expirer) {
            return Err(EntDbError::Forbidden);
        }
        if motif.is_some_and(|m| !code_valide(m, 60) || m.len() < 2) {
            return Err(refus(RefusMetier::Invalide, "motif invalide"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ligne = match acteur {
            Some(a) => {
                let sql = format!(
                    "SELECT b.etat, b.expire_le, (b.expire_le <= now()) AS echu FROM ent_brouillon_action b
                      WHERE b.etablissement_id = $1 AND b.id = $3 AND {VISIBLE_PAR_ACTEUR} FOR UPDATE OF b"
                );
                sqlx::query(&sql)
                    .bind(etab)
                    .bind(a)
                    .bind(id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?
            }
            None => sqlx::query(
                "SELECT etat, expire_le, (expire_le <= now()) AS echu FROM ent_brouillon_action
                  WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
            )
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?,
        };
        let ligne = ligne.ok_or_else(introuvable)?;
        let actuel = Etat::depuis_code(&ligne.get::<String, _>("etat"))
            .ok_or(EntDbError::SaisieInvalide("état de brouillon inconnu"))?;
        let echu: bool = ligne.get("echu");

        let (evenement, motif, refuse_apres) =
            if echu && actuel == Etat::Propose && evenement == Evenement::Confirmer {
                (Evenement::Expirer, Some("delai_depasse"), true)
            } else {
                (evenement, motif, false)
            };
        let Ok(suivant) = brouillon::transition(actuel, evenement) else {
            return Err(EntDbError::ConflitDossier(
                "transition de brouillon interdite",
            ));
        };
        sqlx::query("UPDATE ent_brouillon_action SET etat = $3, updated_at = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(suivant.code())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        ecrire_evenement(&mut tx, etab, id, Some(actuel), suivant, acteur, motif).await?;
        tx.commit().await.map_err(db)?;
        if refuse_apres {
            return Err(EntDbError::ConflitDossier("brouillon expiré"));
        }
        Ok(suivant)
    }

    /// Expire en masse les brouillons `propose` dont le délai est dépassé à `maintenant`. Rend le nombre de brouillons expirés.
    /// Un brouillon `confirme` n'expire pas : son exécution est en cours ou à reprendre.
    pub async fn brouillon_expirer_echus(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<u64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<(Uuid,)> = sqlx::query_as(
            "UPDATE ent_brouillon_action SET etat = 'expire', updated_at = now()
              WHERE etablissement_id = $1 AND etat = 'propose' AND expire_le <= $2
          RETURNING id",
        )
        .bind(etab)
        .bind(maintenant)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (id,) in &ids {
            ecrire_evenement(
                &mut tx,
                etab,
                *id,
                Some(Etat::Propose),
                Etat::Expire,
                None,
                Some("delai_depasse"),
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(ids.len() as u64)
    }

    /// Expire les brouillons échus puis efface le contenu (aperçus, paramètres, éléments) de ceux qui n'ont jamais été
    /// confirmés et dont le délai est passé : il n'en reste que l'état. Routine du serveur ; rend le nombre effacé.
    pub async fn brouillon_purger(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<u64, EntDbError> {
        self.brouillon_expirer_echus(etab, maintenant).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "UPDATE ent_brouillon_action SET apercu_texte_scelle = '', commentaire_ia_scelle = NULL, updated_at = now()
              WHERE etablissement_id = $1 AND etat IN ('abandonne', 'expire', 'refuse_reverification')
                AND expire_le <= $2 AND apercu_texte_scelle <> ''
          RETURNING id",
        )
        .bind(etab)
        .bind(maintenant)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for sql in [
            "DELETE FROM ent_brouillon_parametre WHERE etablissement_id = $1 AND brouillon_id = ANY($2)",
            "DELETE FROM ent_brouillon_element WHERE etablissement_id = $1 AND brouillon_id = ANY($2)",
        ] {
            sqlx::query(sql).bind(etab).bind(&ids).execute(&mut *tx).await.map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(ids.len() as u64)
    }

    /// [`PgEnt::brouillon_purger`] pour tous les établissements (planificateur du serveur).
    pub async fn brouillon_purger_tous(&self) -> Result<u64, EntDbError> {
        let etabs = crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("brouillons_purge"),
        )
        .await
        .map_err(db)?;
        let mut n = 0;
        for etab in etabs {
            n += self.brouillon_purger(etab, Utc::now()).await?;
        }
        Ok(n)
    }
}
