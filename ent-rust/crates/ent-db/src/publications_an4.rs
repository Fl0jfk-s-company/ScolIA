//! Publications, lot AN4 : campagnes à attentes (§12 de la conception du socle 17).
//!
//! * Une campagne (nature `campagne`, adressée aux familles) porte une ou plusieurs **attentes**, chacune avec son
//!   échéance. Le 17 ne stocke **aucune réponse** (R-PB3) : l'état de chaque élève se lit chez le propriétaire
//!   (formulaire du 18, pièce du 7, rencontre du 19, facture du 25, prise de connaissance du 17). Ni contenu de
//!   réponse, ni montant ne sortent d'ici.
//! * Relances à J-7, J-3 et J-1 aux seuls non-répondants, par les mêmes filtres que la relance AN3 (jamais un lien
//!   non sollicitable, interdit ou « à ne pas solliciter »), en plage calme (moteur de notifications).
//! * Papier : coupon par élève ; la saisie au guichet n'existe ici que pour la prise de connaissance (les autres
//!   réponses se saisissent chez leur propriétaire).
//! * `publier_depuis` : un autre socle ne crée qu'un **brouillon** au nom de la personne (R-PB44).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::NaiveDate;
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::afaire::{fin_de_journee, Destinataire, Var};
use crate::afaire_sources::{objet_paire, TacheSource};
use crate::documents_pieces::{type_piece, DemandePiece, PortePiece, SujetPiece, CATALOGUE};
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::publications::{introuvable, journal_pub, PublicationVue, PRISE_A_JOUR};
use crate::publications_an3::{JOIGNABLE, SOLLICITABLE};
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Attentes au plus par campagne.
pub const ATTENTES_MAX: usize = 6;
/// Paliers de relance, en jours avant l'échéance (S17-07).
pub const PALIERS_RELANCE: [i64; 3] = [7, 3, 1];
const ECHEANCE_MAX_JOURS: i64 = 366;
/// Socles admis à préparer un brouillon.
const SOCLES_DEPUIS: [&str; 5] = [
    "voyages",
    "reunions",
    "assiduite",
    "postbac",
    "restauration",
];

fn vrai() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Attente {
    #[serde(default)]
    pub id: Uuid,
    pub type_attente: String,
    pub libelle: String,
    pub echeance: NaiveDate,
    #[serde(default = "vrai")]
    pub relances_auto: bool,
    #[serde(default)]
    pub formulaire_id: Option<Uuid>,
    #[serde(default)]
    pub type_piece: Option<String>,
    #[serde(default)]
    pub rencontre_id: Option<Uuid>,
    #[serde(default)]
    pub facture_libelle: Option<String>,
    #[serde(default)]
    pub close: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AttentesSaisie {
    pub attentes: Vec<Attente>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Choix {
    pub id: String,
    pub libelle: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChoixAttentes {
    pub formulaires: Vec<Choix>,
    pub types_piece: Vec<Choix>,
    pub rencontres: Vec<Choix>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneAttente {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    /// `a_jour`, `en_partie` ou `rien`.
    pub synthese: String,
    /// Un état par attente, dans l'ordre de `attentes`.
    pub etats: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClasseAttente {
    pub classe: String,
    pub a_jour: i64,
    pub en_partie: i64,
    pub rien: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SuiviAttentes {
    pub publication_id: Uuid,
    pub titre: String,
    pub attentes: Vec<Attente>,
    pub classes: Vec<ClasseAttente>,
    pub lignes: Vec<LigneAttente>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CouponAttente {
    pub libelle: String,
    pub echeance: NaiveDate,
}

#[derive(Debug, Clone, Serialize)]
pub struct Coupon {
    /// Code de la cible, à reporter à la saisie.
    pub code: String,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub titre: String,
    pub attentes: Vec<CouponAttente>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PapierSaisie {
    pub eleve_id: Uuid,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProlongerAttente {
    pub echeance: NaiveDate,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonAttente {
    pub publication_id: Uuid,
    pub attente_id: Uuid,
    pub titre: String,
    pub type_attente: String,
    pub libelle: String,
    pub echeance: NaiveDate,
    pub eleve_id: Uuid,
    pub eleve_prenom: String,
    pub etat: String,
    /// Écran propriétaire où répondre (vide pour la prise de connaissance : bouton sur l'information).
    pub lien: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PublierDepuis {
    pub socle: String,
    pub nature: String,
    pub titre: String,
    pub corps: String,
    pub public_vise: String,
    #[serde(default)]
    pub criteres: Vec<domain_eleve::publication::CritereAudience>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PassageAttentes {
    pub demandes: usize,
    pub relances: usize,
    pub rappels_j2: usize,
}

fn lien_de(type_attente: &str) -> &'static str {
    match type_attente {
        "formulaire" => "/web/formulaires",
        "document" => "/web/mes-documents",
        "creneau" => "/web/rencontres",
        "paiement" => "/web/mes-factures",
        _ => "",
    }
}

/// Synthèse d'une ligne : les attentes sans objet pour l'élève ne comptent pas.
pub(crate) fn synthese(etats: &[&str]) -> &'static str {
    let utiles: Vec<&&str> = etats
        .iter()
        .filter(|e| !matches!(**e, "non_concerne" | "sans_objet"))
        .collect();
    if utiles.iter().all(|e| **e == "fait") {
        "a_jour"
    } else if utiles
        .iter()
        .any(|e| matches!(**e, "fait" | "en_cours" | "partiel"))
    {
        "en_partie"
    } else {
        "rien"
    }
}

/// Ce qui appelle un geste de la famille (et donc une relance ou une tâche).
pub(crate) fn a_faire(etat: &str) -> bool {
    matches!(etat, "a_faire" | "refuse" | "partiel")
}

fn cellule(x: &str) -> String {
    let x = x.replace([';', '\r', '\n'], " ");
    if x.starts_with(['=', '+', '-', '@', '\t']) {
        format!("'{x}")
    } else {
        x
    }
}

const SELECT_ATTENTE: &str =
    "SELECT id, type_attente, libelle, echeance, relances_auto, formulaire_id, type_piece,
        rencontre_id, facture_libelle, close_le IS NOT NULL AS close FROM ent_pub_attente";

pub(crate) async fn attentes_de(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    publication: Uuid,
) -> Result<Vec<Attente>, EntDbError> {
    Ok(sqlx::query_as(&format!(
        "{SELECT_ATTENTE} WHERE etablissement_id = $1 AND publication_id = $2 ORDER BY ordre, id"
    ))
    .bind(etab)
    .bind(publication)
    .fetch_all(&mut *conn)
    .await?)
}

/// Élèves de l'audience publiée.
pub(crate) async fn eleves_cibles(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    publication: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    let l: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT DISTINCT eleve_id FROM ent_pub_destinataire
          WHERE etablissement_id = $1 AND publication_id = $2 AND retire_le IS NULL AND eleve_id IS NOT NULL",
    )
    .bind(etab)
    .bind(publication)
    .fetch_all(&mut *conn)
    .await?;
    Ok(l.into_iter().map(|x| x.0).collect())
}

/// État de chaque élève pour une attente, lu chez le propriétaire.
pub(crate) async fn etats_attente(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    publication: Uuid,
    a: &Attente,
    eleves: &[Uuid],
) -> Result<HashMap<Uuid, &'static str>, EntDbError> {
    let mut out: HashMap<Uuid, &'static str> = eleves.iter().map(|e| (*e, "a_faire")).collect();
    match a.type_attente.as_str() {
        "prise_connaissance" => {
            let l: Vec<(Uuid,)> = sqlx::query_as(&format!(
                "SELECT DISTINCT d.eleve_id
                   FROM ent_pub_destinataire d
                   JOIN ent_pub_publication p ON p.etablissement_id = d.etablissement_id AND p.id = d.publication_id
                   JOIN ent_pub_lecture l ON l.etablissement_id = d.etablissement_id
                        AND l.publication_id = d.publication_id AND l.user_id = d.user_id
                  WHERE d.etablissement_id = $1 AND d.publication_id = $2 AND d.retire_le IS NULL
                    AND d.eleve_id IS NOT NULL AND {PRISE_A_JOUR}
                 UNION
                 SELECT c.eleve_id FROM ent_pub_attente_cible c
                  WHERE c.etablissement_id = $1 AND c.attente_id = $3 AND c.papier_le IS NOT NULL"
            ))
            .bind(etab)
            .bind(publication)
            .bind(a.id)
            .fetch_all(&mut *conn)
            .await?;
            for (e,) in l {
                out.entry(e).and_modify(|v| *v = "fait");
            }
        }
        "formulaire" => {
            let l: Vec<(Uuid, bool, bool)> = sqlx::query_as(
                "SELECT e.eleve_id,
                        EXISTS (SELECT 1 FROM ent_frm_cible c WHERE c.etablissement_id = $1
                                   AND c.formulaire_id = $2 AND c.eleve_id = e.eleve_id AND c.retire_le IS NULL),
                        EXISTS (SELECT 1 FROM ent_frm_soumission s WHERE s.etablissement_id = $1
                                   AND s.formulaire_id = $2 AND s.eleve_id = e.eleve_id AND s.statut = 'envoyee')
                   FROM unnest($3::uuid[]) AS e(eleve_id)",
            )
            .bind(etab)
            .bind(a.formulaire_id)
            .bind(eleves)
            .fetch_all(&mut *conn)
            .await?;
            for (e, cible, repondu) in l {
                out.insert(
                    e,
                    if repondu {
                        "fait"
                    } else if cible {
                        "a_faire"
                    } else {
                        "non_concerne"
                    },
                );
            }
        }
        "document" => {
            let l: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
                "SELECT c.eleve_id, d.etat,
                        (SELECT p.etat FROM ent_doc_piece p WHERE p.etablissement_id = d.etablissement_id
                            AND p.demande_id = d.id ORDER BY p.deposee_le DESC LIMIT 1)
                   FROM ent_pub_attente_cible c
                   JOIN ent_doc_piece_demande d ON d.etablissement_id = c.etablissement_id AND d.id = c.demande_piece_id
                  WHERE c.etablissement_id = $1 AND c.attente_id = $2",
            )
            .bind(etab)
            .bind(a.id)
            .fetch_all(&mut *conn)
            .await?;
            for (e, demande, piece) in l {
                let v = match (demande.as_str(), piece.as_deref()) {
                    ("satisfaite", _) => "fait",
                    ("sans_objet" | "annulee", _) => "sans_objet",
                    (_, Some("en_quarantaine" | "recue" | "acceptee")) => "en_cours",
                    (_, Some("refusee" | "rejetee" | "infectee")) => "refuse",
                    _ => "a_faire",
                };
                out.entry(e).and_modify(|x| *x = v);
            }
        }
        "creneau" => {
            let l: Vec<(Uuid, bool, bool)> = sqlx::query_as(
                "SELECT e.eleve_id,
                        EXISTS (SELECT 1 FROM ent_creneau_rdv k WHERE k.etablissement_id = $1
                                   AND k.rencontre_id = $2 AND k.statut = 'reserve' AND k.eleve_id = e.eleve_id),
                        EXISTS (SELECT 1 FROM ent_rencontre r
                                  JOIN ent_affectation f ON f.etablissement_id = r.etablissement_id
                                       AND f.classe_id = r.classe_id AND f.eleve_id = e.eleve_id
                                       AND f.date_debut <= ent_aujourdhui_etab($1)
                                       AND (f.date_fin IS NULL OR f.date_fin >= ent_aujourdhui_etab($1))
                                 WHERE r.etablissement_id = $1 AND r.id = $2)
                   FROM unnest($3::uuid[]) AS e(eleve_id)",
            )
            .bind(etab)
            .bind(a.rencontre_id)
            .bind(eleves)
            .fetch_all(&mut *conn)
            .await?;
            for (e, reserve, concerne) in l {
                out.insert(
                    e,
                    if reserve {
                        "fait"
                    } else if concerne {
                        "a_faire"
                    } else {
                        "non_concerne"
                    },
                );
            }
        }
        "paiement" => {
            // Aucun montant ne sort : seulement des drapeaux.
            let l: Vec<(Uuid, bool, bool)> = sqlx::query_as(
                "SELECT l.eleve_id,
                        bool_or(f.statut = 'emise') AS ouverte,
                        bool_or(f.statut = 'soldee' OR EXISTS (SELECT 1 FROM ent_fac_encaissement x
                                 WHERE x.etablissement_id = f.etablissement_id AND x.facture_id = f.id)) AS verse
                   FROM ent_fac_ligne l
                   JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
                  WHERE l.etablissement_id = $1 AND l.eleve_id = ANY($3) AND f.statut IN ('emise', 'soldee')
                    AND f.type_piece = 'facture' AND lower(btrim(l.libelle)) = lower(btrim($2))
                  GROUP BY l.eleve_id",
            )
            .bind(etab)
            .bind(a.facture_libelle.as_deref().unwrap_or_default())
            .bind(eleves)
            .fetch_all(&mut *conn)
            .await?;
            for v in out.values_mut() {
                *v = "non_facture";
            }
            for (e, ouverte, verse) in l {
                out.insert(
                    e,
                    match (ouverte, verse) {
                        (false, _) => "fait",
                        (true, true) => "partiel",
                        (true, false) => "a_faire",
                    },
                );
            }
        }
        _ => {}
    }
    Ok(out)
}

/// Élève → (nom, prénom, classe courante).
async fn identites(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    eleves: &[Uuid],
) -> Result<HashMap<Uuid, (String, String, Option<String>)>, EntDbError> {
    let rows: Vec<(Uuid, String, String, Option<String>)> = sqlx::query_as(
        "SELECT e.id, e.nom, e.prenom,
                (SELECT c.libelle FROM ent_affectation a
                   JOIN ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
                  WHERE a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id AND a.classe_id IS NOT NULL
                    AND a.date_debut <= ent_aujourdhui_etab(e.etablissement_id)
                    AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab(e.etablissement_id))
                  ORDER BY a.date_debut DESC LIMIT 1)
           FROM ent_eleve e WHERE e.etablissement_id = $1 AND e.id = ANY($2)",
    )
    .bind(etab)
    .bind(eleves)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(i, n, p, c)| (i, (n, p, c)))
        .collect())
}

impl PgEnt {
    /// Attentes déclarées (auteur, ou direction).
    pub async fn pub_attentes_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<Attente>, EntDbError> {
        self.pub_visible(etab, user, role, id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let out = attentes_de(&mut tx, etab, id).await?;
        Ok(out)
    }

    /// Ce à quoi une attente peut renvoyer.
    pub async fn pub_attentes_choix_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<ChoixAttentes, EntDbError> {
        self.limite_publieur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let formulaires: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, titre FROM ent_frm_formulaire
              WHERE etablissement_id = $1 AND statut = 'publie' AND unite LIKE 'eleve%'
              ORDER BY publie_le DESC LIMIT 100",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        let rencontres: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, titre FROM ent_rencontre
              WHERE etablissement_id = $1 AND statut IN ('brouillon', 'ouverte') ORDER BY created_at DESC LIMIT 100",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        let choix = |l: Vec<(Uuid, String)>| {
            l.into_iter()
                .map(|(i, t)| Choix {
                    id: i.to_string(),
                    libelle: t,
                })
                .collect::<Vec<_>>()
        };
        Ok(ChoixAttentes {
            formulaires: choix(formulaires),
            types_piece: CATALOGUE
                .iter()
                .filter(|t| {
                    t.demandable
                        && t.code != "autre"
                        && matches!(t.portee, PortePiece::Foyer | PortePiece::Eleve)
                })
                .map(|t| Choix {
                    id: t.code.to_string(),
                    libelle: t.libelle.to_string(),
                })
                .collect(),
            rencontres: choix(rencontres),
        })
    }

    /// Remplace les attentes d'une campagne encore en brouillon (auteur seul : elles font partie de ce que le
    /// valideur voit).
    pub async fn pub_attentes_definir_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        saisie: AttentesSaisie,
    ) -> Result<Vec<Attente>, EntDbError> {
        let (vue, _) = self.pub_visible(etab, user, role, id).await?;
        if vue.auteur_user_id != user {
            return Err(introuvable());
        }
        if !matches!(vue.statut.as_str(), "brouillon" | "renvoyee") {
            return Err(EntDbError::ConflitDossier(
                "les attentes se règlent avant la soumission ; après, on prolonge ou on clôt",
            ));
        }
        if vue.nature != "campagne" || vue.public_vise == "personnels" {
            return Err(EntDbError::ConflitDossier(
                "seule une campagne adressée aux familles ou aux élèves porte des attentes",
            ));
        }
        if saisie.attentes.len() > ATTENTES_MAX {
            return Err(EntDbError::SaisieInvalide(
                "six attentes au plus par campagne",
            ));
        }
        if saisie.attentes.iter().any(|a| a.type_attente == "document") {
            let acteur = Acteur {
                etablissement_id: etab,
                user_id: user,
                role,
            };
            self.exiger_action_documents(&acteur, Action::DocumentsPiecesDemander)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (jour,): (NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1)")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await?;
        sqlx::query(
            "DELETE FROM ent_pub_attente WHERE etablissement_id = $1 AND publication_id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        let mut prise: Option<NaiveDate> = None;
        for (ordre, a) in saisie.attentes.iter().enumerate() {
            let libelle = a.libelle.trim();
            if !(3..=200).contains(&libelle.chars().count()) {
                return Err(EntDbError::SaisieInvalide(
                    "libellé d'attente : 3 à 200 signes",
                ));
            }
            if a.echeance < jour || (a.echeance - jour).num_days() > ECHEANCE_MAX_JOURS {
                return Err(EntDbError::SaisieInvalide(
                    "échéance : entre aujourd'hui et un an",
                ));
            }
            let (mut frm, mut piece, mut renc, mut fac) = (None, None, None, None);
            match a.type_attente.as_str() {
                "prise_connaissance" => {
                    if prise.is_some() {
                        return Err(EntDbError::SaisieInvalide(
                            "une seule prise de connaissance",
                        ));
                    }
                    prise = Some(a.echeance);
                }
                "formulaire" => {
                    let f = a
                        .formulaire_id
                        .ok_or(EntDbError::SaisieInvalide("choisir un formulaire"))?;
                    let ok: Option<(i32,)> = sqlx::query_as(
                        "SELECT 1 FROM ent_frm_formulaire
                          WHERE etablissement_id = $1 AND id = $2 AND statut = 'publie' AND unite LIKE 'eleve%'",
                    )
                    .bind(etab)
                    .bind(f)
                    .fetch_optional(&mut *tx)
                    .await?;
                    ok.ok_or(EntDbError::SaisieInvalide(
                        "formulaire non publié ou sans réponse par élève",
                    ))?;
                    frm = Some(f);
                }
                "document" => {
                    let code = a.type_piece.as_deref().unwrap_or_default();
                    let decl = type_piece(code).filter(|t| {
                        t.demandable
                            && t.code != "autre"
                            && matches!(t.portee, PortePiece::Foyer | PortePiece::Eleve)
                    });
                    piece = Some(
                        decl.ok_or(EntDbError::SaisieInvalide("type de pièce inconnu"))?
                            .code,
                    );
                }
                "creneau" => {
                    let r = a
                        .rencontre_id
                        .ok_or(EntDbError::SaisieInvalide("choisir une rencontre"))?;
                    let ok: Option<(i32,)> = sqlx::query_as(
                        "SELECT 1 FROM ent_rencontre WHERE etablissement_id = $1 AND id = $2 AND statut <> 'close'",
                    )
                    .bind(etab)
                    .bind(r)
                    .fetch_optional(&mut *tx)
                    .await?;
                    ok.ok_or(EntDbError::SaisieInvalide("rencontre introuvable ou close"))?;
                    renc = Some(r);
                }
                "paiement" => {
                    let l = a
                        .facture_libelle
                        .as_deref()
                        .unwrap_or_default()
                        .trim()
                        .to_string();
                    if !(3..=120).contains(&l.chars().count()) {
                        return Err(EntDbError::SaisieInvalide(
                            "indiquer le libellé exact de la ligne de facture (3 à 120 signes)",
                        ));
                    }
                    fac = Some(l);
                }
                _ => return Err(EntDbError::SaisieInvalide("type d'attente inconnu")),
            }
            sqlx::query(
                "INSERT INTO ent_pub_attente (id, etablissement_id, publication_id, type_attente, libelle, echeance,
                        relances_auto, formulaire_id, type_piece, rencontre_id, facture_libelle, ordre)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(&a.type_attente)
            .bind(libelle)
            .bind(a.echeance)
            .bind(a.relances_auto)
            .bind(frm)
            .bind(piece)
            .bind(renc)
            .bind(fac)
            .bind(ordre as i16)
            .execute(&mut *tx)
            .await?;
        }
        if let Some(e) = prise {
            sqlx::query(
                "UPDATE ent_pub_publication SET prise_connaissance_requise = true, prise_connaissance_echeance = $3,
                        modifie_le = now()
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(e)
            .execute(&mut *tx)
            .await?;
        }
        let motif = format!("attentes : {}", saisie.attentes.len());
        journal_pub(&mut tx, etab, id, "suivi_regle", user, Some(&motif)).await?;
        let out = attentes_de(&mut tx, etab, id).await?;
        tx.commit().await?;
        Ok(out)
    }

    async fn pub_attentes_tableau(
        &self,
        etab: Uuid,
        vue: &PublicationVue,
        limite: Option<std::collections::HashSet<Uuid>>,
    ) -> Result<SuiviAttentes, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let attentes = attentes_de(&mut tx, etab, vue.id).await?;
        let mut eleves = eleves_cibles(&mut tx, etab, vue.id).await?;
        if let Some(permis) = limite {
            eleves.retain(|e| permis.contains(e));
        }
        let mut colonnes = Vec::new();
        for a in &attentes {
            colonnes.push(etats_attente(&mut tx, etab, vue.id, a, &eleves).await?);
        }
        let idents = identites(&mut tx, etab, &eleves).await?;
        let mut lignes: Vec<LigneAttente> = eleves
            .iter()
            .map(|e| {
                let etats: Vec<&str> = colonnes
                    .iter()
                    .map(|c| c.get(e).copied().unwrap_or("a_faire"))
                    .collect();
                let (nom, prenom, classe) = idents.get(e).cloned().unwrap_or_default();
                LigneAttente {
                    eleve_id: *e,
                    nom,
                    prenom,
                    classe,
                    synthese: synthese(&etats).to_string(),
                    etats: etats.iter().map(|s| s.to_string()).collect(),
                }
            })
            .collect();
        lignes.sort_by_key(|l| {
            (
                l.classe.clone(),
                l.nom.to_lowercase(),
                l.prenom.to_lowercase(),
            )
        });
        let mut classes: BTreeMap<String, ClasseAttente> = BTreeMap::new();
        for l in &lignes {
            let libelle = l
                .classe
                .clone()
                .unwrap_or_else(|| "Sans classe".to_string());
            let c = classes.entry(libelle.clone()).or_insert(ClasseAttente {
                classe: libelle,
                a_jour: 0,
                en_partie: 0,
                rien: 0,
            });
            match l.synthese.as_str() {
                "a_jour" => c.a_jour += 1,
                "en_partie" => c.en_partie += 1,
                _ => c.rien += 1,
            }
        }
        Ok(SuiviAttentes {
            publication_id: vue.id,
            titre: vue.titre.clone(),
            attentes,
            classes: classes.into_values().collect(),
            lignes,
        })
    }

    /// Tableau par élève et par classe (auteur, ou direction).
    pub async fn pub_attentes_suivi_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<SuiviAttentes, EntDbError> {
        let (vue, limite) = self.pub_visible(etab, user, role, id).await?;
        self.pub_attentes_tableau(etab, &vue, limite).await
    }

    /// « À jour / pas à jour » par classe, sans le contenu des réponses ; journalisé.
    pub async fn pub_attentes_csv_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<String, EntDbError> {
        let s = self
            .pub_attentes_suivi_for_actor(etab, user, role, id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        journal_pub(&mut tx, etab, id, "preuve_exportee", user, Some("attentes")).await?;
        tx.commit().await?;
        let mut csv = String::from("\u{feff}classe;nom;prenom;situation");
        for a in &s.attentes {
            csv.push(';');
            csv.push_str(&cellule(&a.libelle));
        }
        csv.push_str("\r\n");
        for l in &s.lignes {
            csv.push_str(&format!(
                "{};{};{};{}",
                cellule(l.classe.as_deref().unwrap_or_default()),
                cellule(&l.nom),
                cellule(&l.prenom),
                if l.synthese == "a_jour" {
                    "à jour"
                } else {
                    "pas à jour"
                },
            ));
            for e in &l.etats {
                csv.push(';');
                csv.push_str(match e.as_str() {
                    "fait" => "fait",
                    "en_cours" => "en contrôle",
                    "partiel" => "partiel",
                    "refuse" => "à refaire",
                    "non_concerne" | "sans_objet" => "sans objet",
                    "non_facture" => "pas encore facturé",
                    _ => "attendu",
                });
            }
            csv.push_str("\r\n");
        }
        Ok(csv)
    }

    /// Coupons nominatifs des élèves qui ne sont pas à jour.
    pub async fn pub_attentes_coupons_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<Coupon>, EntDbError> {
        let s = self
            .pub_attentes_suivi_for_actor(etab, user, role, id)
            .await?;
        Ok(s.lignes
            .iter()
            .filter(|l| l.synthese != "a_jour")
            .map(|l| Coupon {
                code: format!(
                    "{}-{}",
                    &id.simple().to_string()[..4],
                    &l.eleve_id.simple().to_string()[..8]
                ),
                eleve_id: l.eleve_id,
                nom: l.nom.clone(),
                prenom: l.prenom.clone(),
                classe: l.classe.clone(),
                titre: s.titre.clone(),
                attentes: s
                    .attentes
                    .iter()
                    .zip(&l.etats)
                    .filter(|(a, e)| !a.close && a_faire(e))
                    .map(|(a, _)| CouponAttente {
                        libelle: a.libelle.clone(),
                        echeance: a.echeance,
                    })
                    .collect(),
            })
            .filter(|c| !c.attentes.is_empty())
            .collect())
    }

    /// Coupon papier rendu : prise de connaissance seulement.
    pub async fn pub_attente_papier_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        attente: Uuid,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        let (_, limite) = self.pub_visible(etab, user, role, id).await?;
        if limite.is_some_and(|l| !l.contains(&eleve)) {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let a = attentes_de(&mut tx, etab, id)
            .await?
            .into_iter()
            .find(|a| a.id == attente)
            .ok_or_else(introuvable)?;
        if a.type_attente != "prise_connaissance" {
            return Err(EntDbError::ConflitDossier(
                "cette réponse se saisit dans l'écran qui la porte (formulaire, pièce, rendez-vous, paiement)",
            ));
        }
        if !eleves_cibles(&mut tx, etab, id).await?.contains(&eleve) {
            return Err(introuvable());
        }
        sqlx::query(
            "INSERT INTO ent_pub_attente_cible (etablissement_id, attente_id, eleve_id, papier_le, papier_par_user_id)
             VALUES ($1,$2,$3, ent_aujourdhui_etab($1), $4)
             ON CONFLICT (etablissement_id, attente_id, eleve_id)
             DO UPDATE SET papier_le = EXCLUDED.papier_le, papier_par_user_id = EXCLUDED.papier_par_user_id",
        )
        .bind(etab)
        .bind(attente)
        .bind(eleve)
        .bind(user)
        .execute(&mut *tx)
        .await?;
        journal_pub(
            &mut tx,
            etab,
            id,
            "suivi_regle",
            user,
            Some("coupon papier saisi"),
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Prolonger (`Some`) ou clôturer (`None`) une attente ; tracé.
    pub async fn pub_attente_echeance_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        attente: Uuid,
        echeance: Option<NaiveDate>,
    ) -> Result<Vec<Attente>, EntDbError> {
        self.pub_visible(etab, user, role, id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (jour,): (NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1)")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await?;
        if echeance.is_some_and(|e| e < jour || (e - jour).num_days() > ECHEANCE_MAX_JOURS) {
            return Err(EntDbError::SaisieInvalide(
                "échéance : entre aujourd'hui et un an",
            ));
        }
        let n = sqlx::query(
            "UPDATE ent_pub_attente
                SET echeance = COALESCE($4, echeance),
                    close_le = CASE WHEN $4::date IS NULL THEN now() END,
                    close_par_user_id = CASE WHEN $4::date IS NULL THEN $5::uuid END
              WHERE etablissement_id = $1 AND publication_id = $2 AND id = $3",
        )
        .bind(etab)
        .bind(id)
        .bind(attente)
        .bind(echeance)
        .bind(user)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        let motif = match echeance {
            Some(e) => format!("attente prolongée au {}", e.format("%d/%m/%Y")),
            None => "attente close".to_string(),
        };
        journal_pub(&mut tx, etab, id, "suivi_regle", user, Some(&motif)).await?;
        let out = attentes_de(&mut tx, etab, id).await?;
        tx.commit().await?;
        Ok(out)
    }

    /// Les attentes encore ouvertes adressées au compte, enfant par enfant.
    pub async fn pub_mes_attentes_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<MonAttente>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lignes: Vec<(Uuid, String, Uuid, String)> = sqlx::query_as(&format!(
            "SELECT p.id, v.titre, d.eleve_id, e.prenom
               FROM ent_pub_destinataire d
               JOIN ent_pub_publication p ON p.etablissement_id = d.etablissement_id AND p.id = d.publication_id
                    AND p.statut = 'publiee' AND p.nature = 'campagne'
                    AND NOT ent_pub_est_suspendue(p.etablissement_id, p.id)
               JOIN ent_pub_version v ON v.etablissement_id = p.etablissement_id AND v.publication_id = p.id
                    AND v.numero = p.version_courante
               JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
              WHERE d.etablissement_id = $1 AND d.user_id = $2 AND d.retire_le IS NULL AND {}
              ORDER BY p.publiee_le DESC, p.id LIMIT 200",
            crate::publications::CONDITION_LIEN
        ))
        .bind(etab)
        .bind(user)
        .bind(role)
        .fetch_all(&mut *tx)
        .await?;
        let mut par_pub: Vec<(Uuid, String, Vec<(Uuid, String)>)> = Vec::new();
        for (p, titre, eleve, prenom) in lignes {
            match par_pub.iter_mut().find(|x| x.0 == p) {
                Some(x) => x.2.push((eleve, prenom)),
                None => par_pub.push((p, titre, vec![(eleve, prenom)])),
            }
        }
        let mut out = Vec::new();
        for (p, titre, enfants) in par_pub {
            let ids: Vec<Uuid> = enfants.iter().map(|x| x.0).collect();
            for a in attentes_de(&mut tx, etab, p).await? {
                if a.close {
                    continue;
                }
                let etats = etats_attente(&mut tx, etab, p, &a, &ids).await?;
                for (eleve, prenom) in &enfants {
                    let etat = etats.get(eleve).copied().unwrap_or("a_faire");
                    if matches!(etat, "non_concerne" | "sans_objet") {
                        continue;
                    }
                    out.push(MonAttente {
                        publication_id: p,
                        attente_id: a.id,
                        titre: titre.clone(),
                        type_attente: a.type_attente.clone(),
                        libelle: a.libelle.clone(),
                        echeance: a.echeance,
                        eleve_id: *eleve,
                        eleve_prenom: prenom.clone(),
                        etat: etat.to_string(),
                        lien: lien_de(&a.type_attente).to_string(),
                    });
                }
            }
        }
        out.sort_by_key(|a| (!a_faire(&a.etat), a.echeance));
        Ok(out)
    }

    /// Un autre socle prépare un **brouillon** au nom de la personne : jamais publié sans geste humain.
    pub async fn pub_publier_depuis_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        d: PublierDepuis,
    ) -> Result<PublicationVue, EntDbError> {
        if !SOCLES_DEPUIS.contains(&d.socle.as_str()) {
            return Err(EntDbError::SaisieInvalide("origine inconnue"));
        }
        let vue = self
            .pub_creer_for_actor(
                etab,
                user,
                role,
                domain_eleve::publication::CreerPublication {
                    etablissement_id: etab,
                    auteur_user_id: user,
                    nature: d.nature,
                    rubrique_code: None,
                    titre: d.titre,
                    chapeau: None,
                    corps: d.corps,
                    public_vise: d.public_vise,
                    importance: "normale".into(),
                    justification_importance: None,
                    criteres: d.criteres,
                },
            )
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query("UPDATE ent_pub_publication SET origine_socle = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(vue.id)
            .bind(&d.socle)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(vue)
    }

    /// Passage périodique d'un établissement : demandes de pièces des campagnes parties, relances J-7/J-3/J-1,
    /// rappel J-2 des invitations. Idempotent.
    pub async fn pub_an4_passage(&self, etab: Uuid) -> Result<PassageAttentes, EntDbError> {
        Ok(PassageAttentes {
            demandes: self.pub_an4_demandes(etab).await?,
            relances: self.pub_an4_relances(etab).await?,
            rappels_j2: self.pub_an4_rappels_j2(etab).await?,
        })
    }

    async fn pub_an4_demandes(&self, etab: Uuid) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // Campagne retirée : les demandes de pièces qu'elle a ouvertes (et elles seules) sont annulées.
        sqlx::query(
            "UPDATE ent_doc_piece_demande d
                SET etat = 'annulee', cloturee_le = now(), cloture_motif = 'campagne retirée'
               FROM ent_pub_attente a
               JOIN ent_pub_publication p ON p.etablissement_id = a.etablissement_id AND p.id = a.publication_id
              WHERE d.etablissement_id = $1 AND a.etablissement_id = d.etablissement_id AND p.statut = 'retiree'
                AND d.brique_demandeuse = 'publications' AND d.reference_externe = a.id AND d.etat = 'ouverte'",
        )
        .bind(etab)
        .execute(&mut *tx)
        .await?;
        let lignes: Vec<(Uuid, Uuid, String, String, NaiveDate, Uuid, String)> = sqlx::query_as(
            "SELECT a.id, a.publication_id, a.type_piece, a.libelle, a.echeance, p.auteur_user_id, m.role
               FROM ent_pub_attente a
               JOIN ent_pub_publication p ON p.etablissement_id = a.etablissement_id AND p.id = a.publication_id
                    AND p.statut = 'publiee'
               JOIN LATERAL (SELECT role FROM ent_membership m
                              WHERE m.etablissement_id = p.etablissement_id AND m.user_id = p.auteur_user_id
                              ORDER BY role LIMIT 1) m ON true
              WHERE a.etablissement_id = $1 AND a.type_attente = 'document' AND a.demandes_faites_le IS NULL",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        let mut a_faire_par_attente = Vec::new();
        for l in lignes {
            let eleves = eleves_cibles(&mut tx, etab, l.1).await?;
            a_faire_par_attente.push((l, eleves));
        }
        tx.commit().await?;
        let mut n = 0;
        for ((attente, _, code, libelle, echeance, auteur, role), eleves) in a_faire_par_attente {
            let acteur = Acteur {
                etablissement_id: etab,
                user_id: auteur,
                role: &role,
            };
            for eleve in eleves {
                let demande = self
                    .demander_piece_for_actor(
                        &acteur,
                        DemandePiece {
                            type_code: code.clone(),
                            sujet: SujetPiece::Eleve(eleve),
                            motif_affiche: libelle.clone(),
                            echeance: Some(echeance),
                            obligatoire: true,
                            brique: "publications".into(),
                            reference_externe: Some(attente),
                        },
                    )
                    .await;
                match demande {
                    Ok(d) => {
                        let mut tx = TenantTx::begin(self.pool(), etab).await?;
                        sqlx::query(
                            "INSERT INTO ent_pub_attente_cible (etablissement_id, attente_id, eleve_id, demande_piece_id)
                             VALUES ($1,$2,$3,$4)
                             ON CONFLICT (etablissement_id, attente_id, eleve_id)
                             DO UPDATE SET demande_piece_id = EXCLUDED.demande_piece_id",
                        )
                        .bind(etab)
                        .bind(attente)
                        .bind(eleve)
                        .bind(d.demande_id)
                        .execute(&mut *tx)
                        .await?;
                        tx.commit().await?;
                        n += 1;
                    }
                    Err(e) => tracing::warn!(error = %e, "demande de pièce d'une campagne refusée"),
                }
            }
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            sqlx::query("UPDATE ent_pub_attente SET demandes_faites_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(attente)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
        }
        Ok(n)
    }

    async fn pub_an4_relances(&self, etab: Uuid) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (jour,): (NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1)")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await?;
        let echeances: Vec<NaiveDate> = PALIERS_RELANCE
            .iter()
            .map(|j| jour + chrono::Duration::days(*j))
            .collect();
        let pubs: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT a.id, a.publication_id, v.titre
               FROM ent_pub_attente a
               JOIN ent_pub_publication p ON p.etablissement_id = a.etablissement_id AND p.id = a.publication_id
                    AND p.statut = 'publiee' AND NOT ent_pub_est_suspendue(p.etablissement_id, p.id)
               JOIN ent_pub_version v ON v.etablissement_id = p.etablissement_id AND v.publication_id = p.id
                    AND v.numero = p.version_courante
              WHERE a.etablissement_id = $1 AND a.relances_auto AND a.close_le IS NULL AND a.echeance = ANY($2)
                AND a.derniere_relance_jour IS DISTINCT FROM $3
              ORDER BY a.publication_id, a.ordre
                FOR UPDATE OF a SKIP LOCKED",
        )
        .bind(etab)
        .bind(&echeances)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await?;
        let maintenant = chrono::Utc::now();
        let mut n = 0;
        for (attente, publication, titre) in pubs {
            let Some(a) = attentes_de(&mut tx, etab, publication)
                .await?
                .into_iter()
                .find(|a| a.id == attente)
            else {
                continue;
            };
            let eleves = eleves_cibles(&mut tx, etab, publication).await?;
            let etats = etats_attente(&mut tx, etab, publication, &a, &eleves).await?;
            let manquants: Vec<Uuid> = eleves
                .iter()
                .filter(|e| etats.get(*e).is_some_and(|x| a_faire(x)))
                .copied()
                .collect();
            let cibles: Vec<(Uuid, Option<Uuid>, bool)> = sqlx::query_as(&format!(
                "SELECT DISTINCT d.user_id, d.eleve_id,
                        EXISTS (SELECT 1 FROM ent_eleve_compte ec WHERE ec.etablissement_id = d.etablissement_id
                                   AND ec.user_id = d.user_id)
                   FROM ent_pub_destinataire d
                  WHERE d.etablissement_id = $1 AND d.publication_id = $2 AND d.retire_le IS NULL
                    AND d.eleve_id = ANY($3) AND {JOIGNABLE} AND {SOLLICITABLE}
                  ORDER BY d.user_id, d.eleve_id"
            ))
            .bind(etab)
            .bind(publication)
            .bind(&manquants)
            .fetch_all(&mut *tx)
            .await?;
            let palier = (a.echeance - jour).num_days() as i32;
            let source = objet_paire("pubatt.relance", attente, a_date(a.echeance), palier);
            let mut vus = BTreeSet::new();
            for (user, eleve, compte_eleve) in cibles {
                if !vus.insert(user) {
                    continue;
                }
                notifier_personne(
                    &mut tx,
                    EnvoiAPlanifier {
                        etablissement_id: etab,
                        user_id: user,
                        kind: "annonce",
                        titre: &titre,
                        corps: "Une réponse est attendue : voir dans l'ENT.",
                        eleve_id: eleve,
                        notification_id: None,
                        source_type: "systeme",
                        source_id: publication,
                        cle_dedup: format!("pubatt:{attente}:{}:{palier}", a.echeance),
                        droit_requis: if compte_eleve { None } else { Some("lien") },
                        regroupable: false,
                        canaux_voulus: &["email", "push"],
                    },
                    source,
                    maintenant,
                )
                .await?;
                n += 1;
            }
            sqlx::query("UPDATE ent_pub_attente SET derniere_relance_jour = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(attente)
                .bind(jour)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(n)
    }

    /// Rappel à J-2 aux invités qui viennent ou n'ont pas répondu (une fois par invitation).
    async fn pub_an4_rappels_j2(&self, etab: Uuid) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let evenements: Vec<(Uuid,)> = sqlx::query_as(
            "UPDATE ent_evt_invitation i SET rappel_j2_le = now()
               FROM ent_agenda_evenement v
              WHERE i.etablissement_id = $1 AND v.etablissement_id = i.etablissement_id AND v.id = i.evenement_id
                AND i.etat <> 'brouillon' AND i.rappel_j2_le IS NULL AND v.statut = 'publie'
                AND (v.debut AT TIME ZONE ent_internat_fuseau($1))::date = ent_aujourdhui_etab($1) + 2
              RETURNING i.evenement_id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        let maintenant = chrono::Utc::now();
        let mut n = 0;
        for (evenement,) in evenements {
            let invites: Vec<(Uuid, Uuid)> = sqlx::query_as(
                "SELECT id, personne_id FROM ent_evt_invite
                  WHERE etablissement_id = $1 AND evenement_id = $2 AND personne_id IS NOT NULL
                    AND etat IN ('invite', 'vient')",
            )
            .bind(etab)
            .bind(evenement)
            .fetch_all(&mut *tx)
            .await?;
            let mut vus = BTreeSet::new();
            for (invite, user) in invites {
                if !vus.insert(user) {
                    continue;
                }
                notifier_personne(
                    &mut tx,
                    EnvoiAPlanifier {
                        etablissement_id: etab,
                        user_id: user,
                        kind: "annonce",
                        titre: "Rappel : événement dans deux jours",
                        corps: "Un événement auquel vous êtes invité a lieu dans deux jours. Détail dans l'ENT.",
                        eleve_id: None,
                        notification_id: None,
                        source_type: "systeme",
                        source_id: evenement,
                        cle_dedup: format!("evtj2:{invite}"),
                        droit_requis: None,
                        regroupable: false,
                        canaux_voulus: &["email", "push"],
                    },
                    objet_paire("evt.j2", evenement, user, 0),
                    maintenant,
                )
                .await?;
                n += 1;
            }
        }
        tx.commit().await?;
        Ok(n)
    }
}

/// « À faire » : un enfant pour qui une campagne attend encore un geste (socle 29).
pub(crate) async fn taches_attentes(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    objets: Option<&[Uuid]>,
) -> Result<Vec<TacheSource>, EntDbError> {
    let pubs: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT p.id FROM ent_pub_publication p
          WHERE p.etablissement_id = $1 AND p.statut = 'publiee' AND p.nature = 'campagne'
            AND NOT ent_pub_est_suspendue(p.etablissement_id, p.id)
            AND EXISTS (SELECT 1 FROM ent_pub_attente a WHERE a.etablissement_id = p.etablissement_id
                           AND a.publication_id = p.id AND a.close_le IS NULL
                           AND a.echeance >= ent_aujourdhui_etab($1))
          ORDER BY p.publiee_le DESC LIMIT 200",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::new();
    for (publication,) in pubs {
        let eleves = eleves_cibles(conn, etab, publication).await?;
        let eleves: Vec<Uuid> = eleves
            .into_iter()
            .filter(|e| {
                objets.is_none_or(|o| o.contains(&objet_paire("pubatt", publication, *e, 0)))
            })
            .collect();
        if eleves.is_empty() {
            continue;
        }
        // Échéance la plus proche de ce qui manque, par élève.
        let mut manque: BTreeMap<Uuid, NaiveDate> = BTreeMap::new();
        let jour: (NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1)")
            .bind(etab)
            .fetch_one(&mut *conn)
            .await?;
        for a in attentes_de(conn, etab, publication).await? {
            if a.close || a.echeance < jour.0 {
                continue;
            }
            let etats = etats_attente(conn, etab, publication, &a, &eleves).await?;
            for (e, etat) in etats {
                if a_faire(etat) {
                    let v = manque.entry(e).or_insert(a.echeance);
                    *v = (*v).min(a.echeance);
                }
            }
        }
        for (eleve, echeance) in manque {
            let dest: Vec<(Uuid, String)> = sqlx::query_as(&format!(
                "SELECT DISTINCT d.user_id, el.prenom
                   FROM ent_pub_destinataire d
                   JOIN ent_eleve el ON el.etablissement_id = d.etablissement_id AND el.id = d.eleve_id
                  WHERE d.etablissement_id = $1 AND d.publication_id = $2 AND d.eleve_id = $3
                    AND d.retire_le IS NULL AND {JOIGNABLE} AND {SOLLICITABLE}"
            ))
            .bind(etab)
            .bind(publication)
            .bind(eleve)
            .fetch_all(&mut *conn)
            .await?;
            let Some(prenom) = dest.first().map(|d| d.1.clone()) else {
                continue;
            };
            out.push(TacheSource {
                objet_id: objet_paire("pubatt", publication, eleve, 0),
                eleve_id: Some(eleve),
                valeurs: vec![(Var::Prenom, prenom)],
                destinataires: dest.iter().map(|d| Destinataire::Compte(d.0)).collect(),
                echeance_le: Some(fin_de_journee(conn, etab, echeance).await?),
            });
        }
    }
    Ok(out)
}

/// « À faire » : invitation à un événement restée sans réponse.
pub(crate) async fn taches_invitations(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    objets: Option<&[Uuid]>,
) -> Result<Vec<TacheSource>, EntDbError> {
    let l: Vec<(Uuid, Uuid, Option<chrono::DateTime<chrono::Utc>>)> = sqlx::query_as(
        "SELECT i.id, i.personne_id, COALESCE(r.reponse_avant, v.debut)
           FROM ent_evt_invite i
           JOIN ent_evt_invitation r ON r.etablissement_id = i.etablissement_id AND r.evenement_id = i.evenement_id
           JOIN ent_agenda_evenement v ON v.etablissement_id = i.etablissement_id AND v.id = i.evenement_id
          WHERE i.etablissement_id = $1 AND i.etat = 'invite' AND i.personne_id IS NOT NULL
            AND r.etat = 'ouverte' AND v.statut = 'publie' AND v.debut > now()
            AND (r.reponse_avant IS NULL OR r.reponse_avant > now())
            AND ($2::uuid[] IS NULL OR i.id = ANY($2))
          ORDER BY v.debut, i.id LIMIT 2000",
    )
    .bind(etab)
    .bind(objets)
    .fetch_all(&mut *conn)
    .await?;
    Ok(l.into_iter()
        .map(|(id, user, echeance)| TacheSource {
            objet_id: id,
            eleve_id: None,
            valeurs: vec![],
            destinataires: vec![Destinataire::Compte(user)],
            echeance_le: echeance,
        })
        .collect())
}

/// Identifiant stable d'une date (dédoublonnage des relances : une échéance prolongée relance de nouveau).
fn a_date(d: NaiveDate) -> Uuid {
    use chrono::Datelike;
    Uuid::from_u128(d.num_days_from_ce() as u128)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthese_des_attentes() {
        assert_eq!(synthese(&["fait", "fait", "non_concerne"]), "a_jour");
        assert_eq!(synthese(&["fait", "a_faire"]), "en_partie");
        assert_eq!(synthese(&["a_faire", "non_facture"]), "rien");
        assert!(a_faire("refuse") && !a_faire("en_cours") && !a_faire("non_facture"));
    }
}
