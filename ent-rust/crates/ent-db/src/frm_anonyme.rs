//! Socle 18, lot FO4 — sondages anonymes (`docs/socles/18_FORMULAIRES.md` §12, §21.7 ; FRM-225 à FRM-232, règles R-FC29, S18-07).
//!
//! Ce que la promesse « l'établissement ne peut pas relier votre réponse à votre nom » exige, et ce que ce module fait :
//!
//! 1. **Deux tables sans clé commune** : la participation (`ent_frm_participation`, jour seulement) et la réponse
//!    (`ent_frm_soumission_anonyme` / `ent_frm_valeur_anonyme`, identifiants aléatoires, jour d'écriture, numéro de lot).
//!    Aucun compte, aucune adresse IP, aucun appareil, aucune heure ne reste avec la réponse ; ni le journal, ni l'événement
//!    de réponse nominative ne sont écrits (ils porteraient l'heure et l'acteur).
//! 2. **Écriture différée et mélangée** : la réponse attend dans une file **en mémoire du service** (jamais sur disque) ; elle
//!    s'écrit par lots d'au moins [`TAILLE_LOT`] réponses, dans un ordre aléatoire, ou à la clôture du sondage.
//! 3. **Seuil** : aucun résultat sous [`SEUIL_ANONYMAT`] répondants, suppression complémentaire des cellules (voir
//!    [`masquer_cellules`]) ; pas de ventilation, jamais (les réponses ne portent aucune classe).
//! 4. **Texte libre** désactivé par défaut, avec avertissement quand l'auteur l'active (avant la publication seulement).
//! 5. **Pas de question d'identification** (classe, âge, nom, sexe, date de naissance…), pas de date, d'heure ni de nombre
//!    libre, pas de question « accord », pas de donnée sensible C2.
//!
//! **Limites assumées, écrites dans la notice** ([`NOTICE_ANONYMAT`]) : un administrateur de la plateforme qui observerait les
//! écritures en temps réel pourrait corréler la participation et l'arrivée d'un lot ; la file est en mémoire d'**un** processus
//! (à l'arrêt du service elle est mise à l'abri, chiffrée, puis reprise au démarrage suivant ; seul un arrêt brutal la perd,
//! la participation restant enregistrée) ; sous [`SEUIL_ANONYMAT`] participants, rien n'est affiché.

use crate::frm_moteur::*;
use crate::frm_service::{
    charger, charger_structure, derniere_publiee, frm_journaliser, introuvable,
};
use crate::notifications::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use uuid::Uuid;

/// Nombre minimal de répondants pour qu'un résultat s'affiche (S18-07).
pub const SEUIL_ANONYMAT: i64 = 5;
/// Nombre minimal de réponses en file avant écriture d'un lot (hors clôture).
pub const TAILLE_LOT: usize = 10;

/// Notice d'anonymat lue par les répondants avant de répondre (FRM-232).
pub const NOTICE_ANONYMAT: &str = "Sondage anonyme : l'établissement ne peut pas relier votre réponse à votre nom. \
Il sait seulement que vous avez participé, pour ne pas vous relancer. Votre réponse est écrite avec d'autres, dans un ordre \
mélangé, sans heure ni compte. Aucun résultat n'est affiché en dessous de 5 répondants. Limite : un administrateur de la \
plateforme qui observerait le service en temps réel pourrait, en théorie, rapprocher votre participation de l'écriture d'un \
lot ; c'est pourquoi les réponses sont écrites par lots. Si ce sondage accepte un texte libre, une réponse écrite peut vous \
identifier : ne signez pas et ne donnez pas de détail reconnaissable.";

/// Racines de mots qui identifient un répondant (pliées : minuscules sans accents).
const RACINES_IDENTIFICATION: [&str; 14] = [
    "ta classe",
    "votre classe",
    "ton nom",
    "votre nom",
    "prenom",
    "date de naissance",
    "ton age",
    "votre age",
    "quel age",
    "ton sexe",
    "votre sexe",
    "ton genre",
    "adresse",
    "telephone",
];

fn question_identifiante(libelle: &str) -> bool {
    let p = plier(libelle);
    RACINES_IDENTIFICATION.iter().any(|r| p.contains(r))
}

/// Contrôle de publication d'un sondage anonyme (FRM-225, §12.1 point 5).
pub fn controler_sondage_anonyme(
    s: &StructureVue,
    unite: &str,
    nature: &str,
    texte_libre: bool,
) -> Result<(), &'static str> {
    if !matches!(unite, "personne" | "eleve_lui_meme") {
        return Err("un sondage anonyme se répond par personne ou par l'élève lui-même");
    }
    if nature != "collecte" {
        return Err("un sondage anonyme est un formulaire de collecte");
    }
    for q in s.sections.iter().flat_map(|sec| sec.questions.iter()) {
        match q.type_question.as_str() {
            "accord" => return Err("un sondage anonyme ne porte pas de question « accord »"),
            "date" | "heure" | "nombre" => {
                return Err("un sondage anonyme n'accepte pas de date, d'heure ni de nombre libre : ils identifient")
            }
            "texte_court" | "texte_long" if !texte_libre => {
                return Err("le texte libre n'est pas activé pour ce sondage anonyme")
            }
            _ => {}
        }
        if q.sensibilite != "C0" {
            return Err("un sondage anonyme ne porte pas de question sensible");
        }
        if question_identifiante(&q.libelle) {
            return Err("une question d'identification (classe, âge, nom, sexe…) est interdite dans un sondage anonyme");
        }
    }
    Ok(())
}

/// Masque les cellules de comptage sous le seuil, puis applique la **suppression complémentaire** : tant que la somme des
/// cellules cachées est non nulle et inférieure au seuil, la plus petite autre cellule non nulle est masquée aussi (sinon
/// le total les ferait retrouver). Rend `None` pour une cellule masquée. Une cellule à zéro n'est jamais masquée.
pub fn masquer_cellules(comptes: &[i64], seuil: i64) -> Vec<Option<i64>> {
    let mut sortie: Vec<Option<i64>> = comptes
        .iter()
        .map(|&c| if c > 0 && c < seuil { None } else { Some(c) })
        .collect();
    loop {
        let cachee: i64 = comptes
            .iter()
            .zip(&sortie)
            .filter(|(_, s)| s.is_none())
            .map(|(c, _)| *c)
            .sum();
        if cachee == 0 || cachee >= seuil {
            break;
        }
        let autre = comptes
            .iter()
            .enumerate()
            .filter(|(i, &c)| sortie[*i].is_some() && c > 0)
            .min_by_key(|(_, &c)| c)
            .map(|(i, _)| i);
        match autre {
            Some(i) => sortie[i] = None,
            None => break,
        }
    }
    sortie
}

// ---------------------------------------------------------------------------------------------------------------------
// File d'attente en mémoire
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Serialize, serde::Deserialize)]
struct EnAttente {
    version_id: Uuid,
    lignes: Vec<(Uuid, LigneValeur)>,
}

type File = Mutex<HashMap<(Uuid, Uuid), Vec<EnAttente>>>;

fn file() -> &'static File {
    static F: OnceLock<File> = OnceLock::new();
    F.get_or_init(|| Mutex::new(HashMap::new()))
}

fn deposer(etab: Uuid, form: Uuid, e: EnAttente) -> usize {
    let mut g = file().lock().unwrap_or_else(|p| p.into_inner());
    let v = g.entry((etab, form)).or_default();
    v.push(e);
    v.len()
}

fn prendre(etab: Uuid, form: Uuid) -> Vec<EnAttente> {
    let mut g = file().lock().unwrap_or_else(|p| p.into_inner());
    g.remove(&(etab, form)).unwrap_or_default()
}

fn remettre(etab: Uuid, form: Uuid, mut l: Vec<EnAttente>) {
    let mut g = file().lock().unwrap_or_else(|p| p.into_inner());
    g.entry((etab, form)).or_default().append(&mut l);
}

/// Ordre aléatoire : tri sur des clés tirées au hasard.
fn melanger(lot: &mut [EnAttente]) {
    lot.sort_by_cached_key(|_| Uuid::new_v4());
}

/// Sondages qui ont des réponses en mémoire.
fn sondages_en_file() -> Vec<(Uuid, Uuid)> {
    file().lock().unwrap_or_else(|p| p.into_inner()).keys().copied().collect()
}

/// Nombre de réponses en file pour ce sondage (tests ; jamais montré aux auteurs : il révélerait le rythme des réponses).
#[cfg(test)]
pub(crate) fn en_file(etab: Uuid, form: Uuid) -> usize {
    let g = file().lock().unwrap_or_else(|p| p.into_inner());
    g.get(&(etab, form)).map_or(0, Vec::len)
}

// ---------------------------------------------------------------------------------------------------------------------
// Types échangés
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct RecuAnonyme {
    pub enregistre: bool,
    pub notice: &'static str,
}

/// État d'un sondage anonyme pour son auteur : jamais de réponse, jamais d'identité.
#[derive(Debug, Clone, Serialize)]
pub struct EtatAnonymat {
    pub anonyme: bool,
    pub texte_libre: bool,
    pub seuil: i64,
    pub taille_lot: usize,
    pub notice: &'static str,
    /// Personnes ayant participé (la participation est connue, la réponse non).
    pub participants: i64,
    /// Destinataires du sondage (élèves ciblés).
    pub cibles: i64,
}

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

fn conflit(m: &'static str) -> EntDbError {
    EntDbError::ConflitDossier(m)
}

impl PgEnt {
    /// À l'arrêt du service : la file de chaque sondage est mélangée, chiffrée et écrite en **une** ligne. Jamais à la réponse :
    /// une ligne qui suivrait chaque participation permettrait de relier les deux. Rend le nombre de réponses mises à l'abri.
    pub async fn frm_anonyme_sauver_file(&self) -> usize {
        let mut sauvees = 0;
        for (etab, form) in sondages_en_file() {
            // Ce qui était déjà à l'abri repart avec le reste.
            if let Err(e) = self.frm_anonyme_reprendre(etab, form).await {
                tracing::warn!(error = %e, "sondage anonyme : reprise avant arrêt impossible");
                continue;
            }
            let mut lot = prendre(etab, form);
            let n = lot.len();
            if n == 0 {
                continue;
            }
            melanger(&mut lot);
            let r: Result<(), EntDbError> = async {
                let clair = serde_json::to_string(&lot).map_err(|_| conflit("file anonyme illisible"))?;
                let scelle = crate::champs_chiffres::ChampsSensibles::depuis_env().sceller("ent_frm_file_anonyme", "contenu", form, &clair)?;
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                sqlx::query("INSERT INTO ent_frm_file_anonyme (etablissement_id, formulaire_id, contenu) VALUES ($1, $2, $3)")
                    .bind(etab)
                    .bind(form)
                    .bind(scelle)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                tx.commit().await.map_err(db)?;
                Ok(())
            }
            .await;
            match r {
                Ok(()) => sauvees += n,
                Err(e) => {
                    tracing::warn!(error = %e, "sondage anonyme : réponses en attente non mises à l'abri");
                    remettre(etab, form, lot);
                }
            }
        }
        sauvees
    }

    /// Remet en mémoire ce qu'un arrêt précédent a mis à l'abri, et efface la ligne.
    async fn frm_anonyme_reprendre(&self, etab: Uuid, form: Uuid) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ligne: Option<String> = sqlx::query_scalar(
            "DELETE FROM ent_frm_file_anonyme WHERE etablissement_id = $1 AND formulaire_id = $2 RETURNING contenu",
        )
        .bind(etab)
        .bind(form)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(scelle) = ligne else {
            return Ok(());
        };
        let clair = crate::champs_chiffres::ChampsSensibles::depuis_env().ouvrir("ent_frm_file_anonyme", "contenu", form, &scelle)?;
        let lot: Vec<EnAttente> = serde_json::from_str(&clair).map_err(|_| conflit("file anonyme illisible"))?;
        tx.commit().await.map_err(db)?;
        remettre(etab, form, lot);
        Ok(())
    }

    /// Activer ou retirer le texte libre d'un sondage anonyme (FRM-229) : avant la première publication, par un auteur.
    pub async fn frm_texte_libre(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        actif: bool,
    ) -> Result<EtatAnonymat, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = self.frm_pour_edition(&mut tx, etab, user, role, id).await?;
        if f.confidentialite != "anonyme" {
            return Err(invalide("le texte libre se règle sur un sondage anonyme"));
        }
        if f.publie_le.is_some() {
            return Err(conflit(
                "le texte libre d'un sondage ne change plus après sa publication",
            ));
        }
        sqlx::query("UPDATE ent_frm_formulaire SET texte_libre_anonyme = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(actif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        frm_journaliser(
            &mut tx,
            etab,
            "texte_libre",
            Some(id),
            None,
            user,
            None,
            Some(if actif { "actif" } else { "inactif" }),
        )
        .await?;
        let e = etat_anonymat(&mut tx, etab, id, f.confidentialite == "anonyme", actif).await?;
        tx.commit().await.map_err(db)?;
        Ok(e)
    }

    /// État d'anonymat d'un formulaire (notice, seuil, participation) : auteur, co-auteur ou `formulaires.gerer`.
    pub async fn frm_anonymat(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<EtatAnonymat, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (f, _) = self.frm_pour_lecture(&mut tx, etab, user, role, id).await?;
        let (libre,): (bool,) = sqlx::query_as(
            "SELECT texte_libre_anonyme FROM ent_frm_formulaire WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        etat_anonymat(&mut tx, etab, id, f.confidentialite == "anonyme", libre).await
    }

    /// Répondre à un sondage anonyme (FRM-172, FRM-226, FRM-227). Le répondant est **calculé** comme pour un formulaire
    /// nominatif (titulaire communicant ou élève) ; seule la participation est écrite maintenant, la réponse entre dans la file.
    /// Une personne ne participe qu'une fois : aucune correction (elle permettrait de retrouver sa réponse).
    pub async fn frm_repondre_anonyme(
        &self,
        etab: Uuid,
        user: Uuid,
        formulaire_id: Uuid,
        valeurs: Vec<ValeurSaisie>,
    ) -> Result<RecuAnonyme, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = charger(&mut tx, etab, formulaire_id).await?;
        if f.confidentialite != "anonyme" {
            return Err(introuvable());
        }
        // Répondant : au moins une cible dont je suis le répondant calculé (même calcul que « à répondre »).
        let eligible: Option<(i32,)> = sqlx::query_as(
            "SELECT 1 FROM ent_frm_cible c
              WHERE c.etablissement_id = $1 AND c.formulaire_id = $2 AND c.retire_le IS NULL
                AND (
                    ($3 <> 'eleve_lui_meme' AND NOT ent_eleve_decide_seul(c.etablissement_id, c.eleve_id)
                     AND EXISTS (SELECT 1 FROM ent_eleve_lien_famille l
                                  WHERE l.etablissement_id = c.etablissement_id AND l.eleve_id = c.eleve_id
                                    AND l.user_id = $4 AND l.autorite_parentale))
                    OR (EXISTS (SELECT 1 FROM ent_eleve_compte k
                                 WHERE k.etablissement_id = c.etablissement_id AND k.eleve_id = c.eleve_id AND k.user_id = $4)
                        AND ($3 = 'eleve_lui_meme' OR ent_eleve_decide_seul(c.etablissement_id, c.eleve_id))))
              LIMIT 1",
        )
        .bind(etab)
        .bind(formulaire_id)
        .bind(&f.unite)
        .bind(user)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if eligible.is_none() {
            return Err(introuvable());
        }
        let maintenant = chrono::Utc::now();
        if f.statut != "publie" || f.ouverture.is_some_and(|o| o > maintenant) {
            return Err(conflit("ce sondage n'est pas ouvert aux réponses"));
        }
        if f.echeance.is_some_and(|e| e <= maintenant) {
            return Err(conflit("l'échéance de ce sondage est passée"));
        }
        let (version_id, numero) = derniere_publiee(&mut tx, etab, formulaire_id)
            .await?
            .ok_or_else(introuvable)?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 19))")
            .bind(format!("{etab}:{formulaire_id}:{user}"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let (deja,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_frm_participation WHERE etablissement_id = $1 AND formulaire_id = $2 AND user_id = $3)",
        )
        .bind(etab)
        .bind(formulaire_id)
        .bind(user)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Err(conflit("vous avez déjà participé à ce sondage"));
        }
        // Contrôle des valeurs (mêmes règles que le formulaire nominatif).
        let s = charger_structure(&mut tx, etab, formulaire_id, version_id, numero, true).await?;
        let questions: HashMap<Uuid, &QuestionVue> = s
            .sections
            .iter()
            .flat_map(|sec| sec.questions.iter())
            .map(|q| (q.id, q))
            .collect();
        let mut par_question: HashMap<Uuid, &ValeurSaisie> = HashMap::new();
        for v in &valeurs {
            if par_question.insert(v.question_id, v).is_some() {
                return Err(invalide("une seule réponse par question"));
            }
            questions.get(&v.question_id).ok_or_else(introuvable)?;
        }
        let mut choix: HashMap<Uuid, HashSet<Uuid>> = HashMap::new();
        for v in &valeurs {
            choix.insert(v.question_id, v.option_ids.iter().copied().collect());
        }
        let visibles = questions_visibles(&s, &choix);
        let mut lignes: Vec<(Uuid, LigneValeur)> = Vec::new();
        for sec in &s.sections {
            for q in &sec.questions {
                if !type_repondable(&q.type_question) {
                    continue;
                }
                let donnee = par_question.get(&q.id).copied();
                if !visibles.contains(&q.id) {
                    if donnee.is_some() {
                        return Err(invalide(
                            "une réponse porte sur une question qui n'est pas affichée",
                        ));
                    }
                    continue;
                }
                match donnee {
                    None if q.obligatoire => {
                        return Err(invalide("une question obligatoire n'a pas de réponse"))
                    }
                    None => {}
                    Some(v) => {
                        for l in controler_valeur(q, v).map_err(invalide)? {
                            lignes.push((q.id, l));
                        }
                    }
                }
            }
        }
        sqlx::query(
            "INSERT INTO ent_frm_participation (etablissement_id, formulaire_id, user_id, participe_le)
             VALUES ($1, $2, $3, ent_jour_etablissement($1))",
        )
        .bind(etab)
        .bind(formulaire_id)
        .bind(user)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Ni journal, ni événement : ils porteraient l'acteur et l'heure de la réponse.
        tx.commit().await.map_err(db)?;
        // Une reprise après redémarrage ne bloque jamais la réponse en cours.
        if let Err(e) = self.frm_anonyme_reprendre(etab, formulaire_id).await {
            tracing::warn!(error = %e, "sondage anonyme : file à reprendre illisible");
        }
        let n = deposer(etab, formulaire_id, EnAttente { version_id, lignes });
        if n >= TAILLE_LOT {
            self.frm_anonyme_ecrire(etab, formulaire_id, false).await?;
        }
        Ok(RecuAnonyme {
            enregistre: true,
            notice: NOTICE_ANONYMAT,
        })
    }

    /// Écrire les réponses en file (FRM-226, FRM-231) : par lot d'au moins [`TAILLE_LOT`], ou tout ce qui reste si `force`
    /// (clôture). Ordre mélangé, identifiants aléatoires, jour seulement. Rend le nombre de réponses écrites.
    pub async fn frm_anonyme_ecrire(
        &self,
        etab: Uuid,
        formulaire_id: Uuid,
        force: bool,
    ) -> Result<usize, EntDbError> {
        self.frm_anonyme_reprendre(etab, formulaire_id).await?;
        let mut lot = prendre(etab, formulaire_id);
        if lot.is_empty() || (!force && lot.len() < TAILLE_LOT) {
            remettre(etab, formulaire_id, lot);
            return Ok(0);
        }
        melanger(&mut lot);
        let ordre = lot;
        match self.ecrire_lot(etab, formulaire_id, &ordre).await {
            Ok(n) => Ok(n),
            Err(e) => {
                remettre(etab, formulaire_id, ordre);
                Err(e)
            }
        }
    }

    async fn ecrire_lot(
        &self,
        etab: Uuid,
        formulaire_id: Uuid,
        lot: &[EnAttente],
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (numero,): (i32,) = sqlx::query_as(
            "SELECT COALESCE(max(lot_numero), 0) + 1 FROM ent_frm_soumission_anonyme WHERE etablissement_id = $1 AND formulaire_id = $2",
        )
        .bind(etab)
        .bind(formulaire_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        for e in lot {
            let sid = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_frm_soumission_anonyme (id, etablissement_id, formulaire_id, version_id, lot_numero, ecrit_le)
                 VALUES ($1,$2,$3,$4,$5, ent_jour_etablissement($2))",
            )
            .bind(sid)
            .bind(etab)
            .bind(formulaire_id)
            .bind(e.version_id)
            .bind(numero)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            for (question, l) in &e.lignes {
                sqlx::query(
                    "INSERT INTO ent_frm_valeur_anonyme
                        (id, etablissement_id, soumission_id, version_id, question_id, option_id, ligne_id, rang, valeur_texte,
                         valeur_nombre, valeur_date, valeur_heure)
                     VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10::float8::numeric,$11,$12)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(sid)
                .bind(e.version_id)
                .bind(question)
                .bind(l.option_id)
                .bind(l.ligne_id)
                .bind(l.rang)
                .bind(&l.texte)
                .bind(l.nombre)
                .bind(l.date)
                .bind(l.heure)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        // Acteur « système » : le journal ne dit pas qui a répondu, seulement qu'un lot de n réponses est écrit.
        frm_journaliser(
            &mut tx,
            etab,
            "lot_anonyme",
            Some(formulaire_id),
            None,
            Uuid::nil(),
            Some(lot.len() as i32),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(lot.len())
    }
}

async fn etat_anonymat(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    id: Uuid,
    anonyme: bool,
    texte_libre: bool,
) -> Result<EtatAnonymat, EntDbError> {
    let (participants,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_frm_participation WHERE etablissement_id = $1 AND formulaire_id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let (cibles,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_frm_cible WHERE etablissement_id = $1 AND formulaire_id = $2 AND retire_le IS NULL",
    )
    .bind(etab)
    .bind(id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(EtatAnonymat {
        anonyme,
        texte_libre,
        seuil: SEUIL_ANONYMAT,
        taille_lot: TAILLE_LOT,
        notice: NOTICE_ANONYMAT,
        participants,
        cibles,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(t: &str, lib: &str, sens: &str) -> QuestionVue {
        QuestionVue {
            id: Uuid::new_v4(),
            section_id: Uuid::nil(),
            ordre: 1,
            type_question: t.into(),
            libelle: lib.into(),
            aide: None,
            obligatoire: false,
            sensibilite: sens.into(),
            min_nombre: None,
            max_nombre: None,
            longueur_max: None,
            objet_accord_code: None,
            options: vec![],
            lignes: vec![],
            conditions: vec![],
        }
    }

    fn s(qs: Vec<QuestionVue>) -> StructureVue {
        StructureVue {
            formulaire_id: Uuid::nil(),
            version_id: Uuid::nil(),
            numero: 1,
            publiee: false,
            sections: vec![SectionVue {
                id: Uuid::nil(),
                ordre: 1,
                titre: "s".into(),
                aide: None,
                questions: qs,
            }],
        }
    }

    #[test]
    fn controle_du_sondage_anonyme() {
        let ok = s(vec![q("echelle", "Je me sens bien au collège", "C0")]);
        assert!(controler_sondage_anonyme(&ok, "personne", "collecte", false).is_ok());
        assert!(controler_sondage_anonyme(&ok, "foyer", "collecte", false).is_err());
        assert!(controler_sondage_anonyme(&ok, "personne", "mixte", false).is_err());
        let texte = s(vec![q("texte_long", "Un commentaire ?", "C0")]);
        assert!(controler_sondage_anonyme(&texte, "personne", "collecte", false).is_err());
        assert!(controler_sondage_anonyme(&texte, "personne", "collecte", true).is_ok());
        for t in ["date", "heure", "nombre", "accord"] {
            let x = s(vec![q(t, "Question", "C0")]);
            assert!(
                controler_sondage_anonyme(&x, "personne", "collecte", true).is_err(),
                "{t}"
            );
        }
        let ident = s(vec![q(
            "choix_unique",
            "Dans quelle classe es-tu ? Ta classe",
            "C0",
        )]);
        assert!(controler_sondage_anonyme(&ident, "eleve_lui_meme", "collecte", false).is_err());
        let age = s(vec![q("choix_unique", "Quel âge avez-vous ?", "C0")]);
        assert!(controler_sondage_anonyme(&age, "personne", "collecte", false).is_err());
        let sensible = s(vec![q("oui_non", "Question", "C1")]);
        assert!(controler_sondage_anonyme(&sensible, "personne", "collecte", false).is_err());
    }

    #[test]
    fn suppression_des_petites_cellules() {
        // Aucune petite cellule : tout est montré.
        assert_eq!(
            masquer_cellules(&[10, 7, 0], 5),
            vec![Some(10), Some(7), Some(0)]
        );
        // Une seule cellule sous le seuil : la plus petite autre est masquée aussi (le total la ferait retrouver).
        assert_eq!(masquer_cellules(&[10, 2, 7], 5), vec![Some(10), None, None]);
        // Deux cellules masquées : pas de suppression complémentaire.
        assert_eq!(masquer_cellules(&[10, 2, 3], 5), vec![Some(10), None, None]);
        // Un zéro n'est jamais masqué et ne sert pas de cellule complémentaire.
        assert_eq!(masquer_cellules(&[0, 2, 9], 5), vec![Some(0), None, None]);
    }

    #[test]
    fn suppression_jusqu_a_une_somme_cachee_indeductible() {
        // Deux cellules cachées de somme 2 : le total 12 les donnerait ; une troisième est masquée.
        assert_eq!(masquer_cellules(&[10, 1, 1], 5), vec![None, None, None]);
        assert_eq!(
            masquer_cellules(&[10, 1, 1, 7], 5),
            vec![Some(10), None, None, None]
        );
        // Somme cachée au moins égale au seuil : rien de plus.
        assert_eq!(masquer_cellules(&[10, 3, 3], 5), vec![Some(10), None, None]);
    }

    #[test]
    fn la_file_se_vide_par_sondage() {
        let (e, f) = (Uuid::new_v4(), Uuid::new_v4());
        assert_eq!(en_file(e, f), 0);
        let n = deposer(
            e,
            f,
            EnAttente {
                version_id: Uuid::nil(),
                lignes: vec![],
            },
        );
        assert_eq!(n, 1);
        assert_eq!(prendre(e, f).len(), 1);
        assert_eq!(en_file(e, f), 0);
    }
}
