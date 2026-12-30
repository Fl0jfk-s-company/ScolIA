//! Socle 12, AS13 (`assiduite.dicter_appel` : proposition de pointage sur la feuille d'appel, rien n'est écrit ;
//! `assiduite.extraire_declaration` : l'accueil ou la vie scolaire recopie ou dicte ce qu'un responsable vient
//! d'annoncer ; l'ENT propose l'élève et les jours, la personne complète, puis confirme la carte.
//!
//! La lecture de la phrase est **déterministe** (`ent_ia::extraction`) : le texte n'est envoyé à aucun modèle et n'est pas conservé.
//! Le motif et le responsable qui prévient sont **choisis par la personne**, jamais déduits du texte. L'écriture passe par le service
//! de l'écran (`declarer_absence_accueil`), avec ses droits et ses contrôles.

use crate::ia_commandes::{param_uuid, ContexteCommande, Simulation, COMMANDE_ABSENCE_DECLARER};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::DeclarerAbsence;
use chrono::{Datelike, Duration, NaiveDate, NaiveTime};
use domain_eleve::brouillon::{Parametre, Valeur};
use ent_auth::Action;
use ent_ia::extraction::{
    extraire_appel, extraire_declaration, Jour, Marque, Moment, Personne, Refus,
};
use sqlx::PgConnection;
use uuid::Uuid;

/// Longueur maximale de la phrase lue.
pub const TEXTE_MAX: usize = 1000;
/// Au-delà, la phrase désigne trop de monde pour proposer quoi que ce soit.
const CANDIDATS_MAX: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidatEleve {
    pub id: Uuid,
    pub prenom: String,
    pub nom: String,
    pub classe: Option<String>,
    /// Responsables qui peuvent être désignés comme ayant prévenu.
    pub appelants: Vec<(Uuid, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropositionDeclaration {
    /// `instruction`, `qualification` ou `motif` : la phrase n'est pas traitée.
    pub refus: Option<&'static str>,
    pub eleves: Vec<CandidatEleve>,
    /// Plusieurs élèves possibles, ou aucun : la personne choisit.
    pub a_choisir: bool,
    pub debut: Option<NaiveDate>,
    pub fin: Option<NaiveDate>,
    pub moment: &'static str,
    /// Motifs de l'établissement (code, libellé) : aucun n'est présélectionné.
    pub motifs: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarqueDictee {
    pub eleve_id: Uuid,
    pub nom: String,
    /// `absent` ou `retard`.
    pub etat: &'static str,
    pub minutes: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PropositionAppel {
    pub refus: Option<&'static str>,
    pub marques: Vec<MarqueDictee>,
    /// Noms portés par plusieurs élèves de la feuille : à pointer à la main.
    pub ambigus: Vec<String>,
    pub a_verifier: bool,
    pub tous_presents: bool,
    /// Des élèves de la feuille sont exclus de l'assistant : ils se pointent à la main.
    pub hors_ia: bool,
}

const fn code_refus(r: Refus) -> &'static str {
    match r {
        Refus::Instruction => "instruction",
        Refus::Qualification => "qualification",
        Refus::Motif => "motif",
    }
}

/// La date désignée, à partir du jour de l'établissement.
pub(crate) fn date_de(jour: Jour, aujourdhui: NaiveDate) -> Option<NaiveDate> {
    match jour {
        Jour::Aujourdhui => Some(aujourdhui),
        Jour::Demain => aujourdhui.succ_opt(),
        Jour::ApresDemain => Some(aujourdhui + Duration::days(2)),
        Jour::Semaine(n) => {
            let ecart =
                (i64::from(n) - i64::from(aujourdhui.weekday().number_from_monday()) + 7) % 7;
            Some(aujourdhui + Duration::days(if ecart == 0 { 7 } else { ecart }))
        }
        Jour::Quantieme(n) => {
            let ce_mois = aujourdhui
                .with_day(u32::from(n))
                .filter(|d| *d >= aujourdhui);
            ce_mois.or_else(|| {
                aujourdhui
                    .with_day(1)?
                    .checked_add_months(chrono::Months::new(1))?
                    .with_day(u32::from(n))
            })
        }
        Jour::Date(n, mois) => {
            let en = |annee| NaiveDate::from_ymd_opt(annee, u32::from(mois), u32::from(n));
            en(aujourdhui.year())
                .filter(|d| *d >= aujourdhui)
                .or_else(|| en(aujourdhui.year() + 1))
        }
    }
}

/// Premier et dernier jour : « du lundi au vendredi » dit un mercredi finit le vendredi qui suit ce lundi.
pub(crate) fn periode_de(
    debut: Option<Jour>,
    fin: Option<Jour>,
    aujourdhui: NaiveDate,
) -> (Option<NaiveDate>, Option<NaiveDate>) {
    let d = debut.and_then(|j| date_de(j, aujourdhui));
    let f = fin.and_then(|j| date_de(j, aujourdhui));
    match (d, f, fin) {
        (Some(d), Some(f), Some(j)) if f < d => (Some(d), date_de(j, d)),
        _ => (d, f),
    }
}

fn heures(moment: Moment) -> (Option<NaiveTime>, Option<NaiveTime>) {
    let midi = NaiveTime::from_hms_opt(12, 0, 0);
    match moment {
        Moment::Journee => (None, None),
        Moment::Matin => (None, midi),
        Moment::ApresMidi => (midi, None),
    }
}

async fn responsables(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<Vec<(Uuid, String)>, EntDbError> {
    sqlx::query_as(
        "SELECT DISTINCT u.id, COALESCE(u.display_name, 'responsable sans nom') FROM ent_eleve_lien_communicant c
           JOIN ent_user u ON u.id = c.user_id
          WHERE c.etablissement_id = $1 AND c.eleve_id = $2 ORDER BY 2, 1",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(conn)
    .await
    .map_err(db)
}

impl PgEnt {
    /// Lit la phrase et propose une déclaration. Aucune écriture. Droits : assistant ouvert et `absences.declarer`.
    pub async fn ia_extraire_declaration(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        texte: &str,
    ) -> Result<PropositionDeclaration, EntDbError> {
        self.ia_exiger_commande(etab, acteur, role, Action::AbsencesDeclarer)
            .await?;
        if texte.trim().is_empty() || texte.chars().count() > TEXTE_MAX {
            return Err(refus("phrase vide ou trop longue"));
        }
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleves: Vec<(Uuid, String, String, Option<String>)> = sqlx::query_as(
            "SELECT id, prenom, nom, classe FROM ent_eleve
              WHERE etablissement_id = $1 AND status = 'actif' AND fusionne_dans IS NULL
              ORDER BY nom, prenom, id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let motifs: Vec<(String, String)> = sqlx::query_as(
            "SELECT code, libelle FROM ent_absence_motif WHERE code <> 'appel'
             UNION
             SELECT code, libelle FROM ent_absence_motif_etab WHERE etablissement_id = $1
             ORDER BY 2, 1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let liste: Vec<Personne<'_>> = eleves
            .iter()
            .map(|e| Personne {
                prenom: &e.1,
                nom: &e.2,
            })
            .collect();
        let vide = |refus| PropositionDeclaration {
            refus,
            eleves: Vec::new(),
            a_choisir: true,
            debut: None,
            fin: None,
            moment: Moment::Journee.code(),
            motifs: motifs.clone(),
        };
        let d = match extraire_declaration(texte, &liste) {
            Ok(d) => d,
            Err(r) => return Ok(vide(Some(code_refus(r)))),
        };
        let mut rangs = d.eleves.certains.clone();
        rangs.extend(d.eleves.ambigus.iter().flatten());
        let seul = rangs.len() == 1;
        // Trop d'homonymes : une liste coupée ferait choisir un autre élève, la personne précise le nom.
        if rangs.len() > CANDIDATS_MAX {
            return Ok(vide(None));
        }
        let ids: Vec<Uuid> = rangs
            .iter()
            .filter_map(|r| eleves.get(*r).map(|e| e.0))
            .collect();
        // Un élève marqué « hors IA » n'est jamais proposé : sa déclaration se fait à l'écran.
        let mut exclus = self.ia_exclus_parmi(etab, &ids).await?;
        // Ni un élève protégé que cette personne ne voit pas (sa fiche, sa classe et ses responsables lui sont cachés).
        exclus.extend(
            self.eleves_caches_au_tiers_conn(&mut tx, etab, acteur, role, &ids)
                .await?,
        );
        let mut candidats = Vec::new();
        for r in rangs {
            let Some(e) = eleves.get(r).filter(|e| !exclus.contains(&e.0)) else {
                continue;
            };
            candidats.push(CandidatEleve {
                id: e.0,
                prenom: e.1.clone(),
                nom: e.2.clone(),
                classe: e.3.clone(),
                appelants: responsables(&mut tx, etab, e.0).await?,
            });
        }
        tx.commit().await.map_err(db)?;
        let (debut, fin) = periode_de(d.debut, d.fin, aujourdhui);
        Ok(PropositionDeclaration {
            // Un élève écarté se comporte comme un nom inconnu.
            a_choisir: !seul || candidats.len() != 1,
            eleves: candidats,
            debut,
            fin,
            moment: d.moment.code(),
            ..vide(None)
        })
    }

    /// Lit un appel dicté contre la feuille `appel_id`. Aucune écriture : la personne reporte puis valide elle-même.
    /// L'accès à la feuille est celui de l'écran d'appel.
    pub async fn ia_dicter_appel(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        appel_id: Uuid,
        texte: &str,
    ) -> Result<PropositionAppel, EntDbError> {
        self.ia_exiger_personnel(etab, acteur, role).await?;
        if texte.trim().is_empty() || texte.chars().count() > TEXTE_MAX {
            return Err(refus("phrase vide ou trop longue"));
        }
        let appel = self.appel_v2_lu(etab, appel_id, acteur, role).await?;
        if appel.etat != "en_cours" {
            return Err(conflit(
                "l'appel est déjà fait : corrigez la ligne à l'écran",
            ));
        }
        let ids: Vec<Uuid> = appel.lignes.iter().map(|l| l.eleve_id).collect();
        let exclus = self.ia_exclus_parmi(etab, &ids).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleves: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT id, prenom, nom FROM ent_eleve
              WHERE etablissement_id = $1 AND id = ANY($2) ORDER BY nom, prenom, id",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let eleves: Vec<_> = eleves
            .into_iter()
            .filter(|e| !exclus.contains(&e.0))
            .collect();
        let liste: Vec<Personne<'_>> = eleves
            .iter()
            .map(|e| Personne {
                prenom: &e.1,
                nom: &e.2,
            })
            .collect();
        let hors_ia = !exclus.is_empty();
        let a = match extraire_appel(texte, &liste) {
            Ok(a) => a,
            Err(r) => {
                return Ok(PropositionAppel {
                    refus: Some(code_refus(r)),
                    hors_ia,
                    ..Default::default()
                })
            }
        };
        let nom = |r: usize| eleves.get(r).map(|e| format!("{} {}", e.1, e.2));
        Ok(PropositionAppel {
            refus: None,
            marques: a
                .marques
                .iter()
                .filter_map(|(r, m)| {
                    let e = eleves.get(*r)?;
                    let (etat, minutes) = match m {
                        Marque::Absent => ("absent", None),
                        Marque::Retard(n) => ("retard", n.map(i32::from)),
                    };
                    Some(MarqueDictee {
                        eleve_id: e.0,
                        nom: format!("{} {}", e.1, e.2),
                        etat,
                        minutes,
                    })
                })
                .collect(),
            ambigus: a
                .ambigus
                .iter()
                .map(|g| {
                    g.iter()
                        .filter_map(|r| nom(*r))
                        .collect::<Vec<_>>()
                        .join(" ou ")
                })
                .collect(),
            a_verifier: a.a_verifier,
            tous_presents: a.tous_presents,
            hors_ia,
        })
    }

    /// Droit sur l'élève visé par la carte, relu à la préparation comme à la confirmation.
    pub(crate) async fn ia_declaration_exiger_eleve(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        params: &[Parametre],
    ) -> Result<(), EntDbError> {
        let eleve = param_uuid(params, "eleve_id")?;
        self.exiger_eleve_visible(etab, acteur, role, eleve).await?;
        self.exiger_action_eleve(etab, acteur, role, Action::AbsencesDeclarer, eleve)
            .await?;
        if !self.ia_exclus_parmi(etab, &[eleve]).await?.is_empty() {
            return Err(refus(
                "cet élève est exclu de l'assistant : passez par l'écran des absences",
            ));
        }
        Ok(())
    }
}

struct Saisie {
    eleve: Uuid,
    appelant: Uuid,
    debut: NaiveDate,
    fin: NaiveDate,
    moment: Moment,
    motif: String,
}

fn saisie(params: &[Parametre]) -> Result<Saisie, EntDbError> {
    let date = |nom: &str| match params.iter().find(|p| p.nom == nom).map(|p| &p.valeur) {
        Some(Valeur::Date(d)) => Ok(*d),
        _ => Err(refus("date manquante")),
    };
    let code = |nom: &str| match params.iter().find(|p| p.nom == nom).map(|p| &p.valeur) {
        Some(Valeur::Code(c)) => Ok(c.clone()),
        _ => Err(refus("choisissez le motif et le moment")),
    };
    let s = Saisie {
        eleve: param_uuid(params, "eleve_id")?,
        appelant: param_uuid(params, "appelant_id")?,
        debut: date("debut")?,
        fin: date("fin")?,
        moment: Moment::depuis_code(&code("moment")?).ok_or_else(|| refus("moment inconnu"))?,
        motif: code("motif")?,
    };
    if s.fin < s.debut {
        return Err(refus("le dernier jour précède le premier"));
    }
    if s.debut != s.fin && s.moment != Moment::Journee {
        return Err(refus("une demi-journée ne porte que sur un seul jour"));
    }
    Ok(s)
}

/// Ce que la carte montre, lu maintenant.
struct Lu {
    eleve: String,
    appelant: String,
    motif: String,
    deja: i64,
}

async fn lire(conn: &mut PgConnection, etab: Uuid, s: &Saisie) -> Result<Lu, EntDbError> {
    let eleve: (String,) = sqlx::query_as(
        "SELECT btrim(prenom || ' ' || nom) FROM ent_eleve WHERE etablissement_id = $1 AND id = $2 AND fusionne_dans IS NULL",
    )
    .bind(etab)
    .bind(s.eleve)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or(EntDbError::Domain(domain_eleve::DomainError::NotFound))?;
    let appelant = responsables(&mut *conn, etab, s.eleve)
        .await?
        .into_iter()
        .find(|(id, _)| *id == s.appelant)
        .ok_or_else(|| refus("la personne qui prévient n'est pas un responsable de cet élève"))?
        .1;
    let motif: (String,) = sqlx::query_as(
        "SELECT libelle FROM ent_absence_motif WHERE code = $2
         UNION ALL
         SELECT libelle FROM ent_absence_motif_etab WHERE etablissement_id = $1 AND code = $2
         LIMIT 1",
    )
    .bind(etab)
    .bind(&s.motif)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(|| refus("motif inconnu"))?;
    let (debut_heure, fin_heure) = heures(s.moment);
    let deja: (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_absence_declaration
          WHERE etablissement_id = $1 AND eleve_id = $2 AND statut = 'active' AND debut_jour = $3 AND fin_jour = $4
            AND debut_heure IS NOT DISTINCT FROM $5 AND fin_heure IS NOT DISTINCT FROM $6",
    )
    .bind(etab)
    .bind(s.eleve)
    .bind(s.debut)
    .bind(s.fin)
    .bind(debut_heure)
    .bind(fin_heure)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(Lu {
        eleve: eleve.0,
        appelant,
        motif: motif.0,
        deja: deja.0,
    })
}

pub(crate) async fn simuler(
    conn: &mut PgConnection,
    ctx: &ContexteCommande<'_>,
    params: &[Parametre],
) -> Result<Simulation, EntDbError> {
    let s = saisie(params)?;
    let lu = lire(conn, ctx.etab, &s).await?;
    let quand = match s.moment {
        Moment::Matin => format!("le {} au matin", s.debut.format("%d/%m/%Y")),
        Moment::ApresMidi => format!("le {} l'après-midi", s.debut.format("%d/%m/%Y")),
        Moment::Journee if s.debut == s.fin => format!("le {}", s.debut.format("%d/%m/%Y")),
        Moment::Journee => format!(
            "du {} au {}",
            s.debut.format("%d/%m/%Y"),
            s.fin.format("%d/%m/%Y")
        ),
    };
    Ok(Simulation {
        apercu_texte: format!(
            "Enregistrer l'absence annoncée de {}, {quand}.\nPrévenu par : {}.\nMotif choisi : {}.\nElle s'annule ensuite à l'écran des absences.",
            lu.eleve, lu.appelant, lu.motif
        ),
        elements: Vec::new(),
        etat_simule: format!(
            "{COMMANDE_ABSENCE_DECLARER}:{}:{}:{}:{}:{}:{};deja:{}",
            s.eleve,
            s.appelant,
            s.debut,
            s.fin,
            s.moment.code(),
            s.motif,
            lu.deja
        ),
        echecs_previsibles: if lu.deja > 0 {
            vec!["deja_declaree"]
        } else {
            Vec::new()
        },
    })
}

pub(crate) async fn executer(
    ent: &PgEnt,
    conn: &mut PgConnection,
    ctx: &ContexteCommande<'_>,
    params: &[Parametre],
) -> Result<String, EntDbError> {
    let s = saisie(params)?;
    let lu = lire(conn, ctx.etab, &s).await?;
    if lu.deja > 0 {
        return Err(conflit("cette absence est déjà déclarée"));
    }
    let (debut_heure, fin_heure) = heures(s.moment);
    ent.declarer_absence_accueil(
        ctx.acteur,
        ctx.role,
        DeclarerAbsence {
            etablissement_id: ctx.etab,
            eleve_id: s.eleve,
            debut_jour: s.debut,
            debut_heure,
            fin_jour: s.fin,
            fin_heure,
            motif: s.motif,
            commentaire: None,
            declarant_nom: Some(lu.appelant),
            declarant_qualite: Some("responsable".to_owned()),
            piece_document_id: None,
        },
    )
    .await?;
    Ok("Absence enregistrée.".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jour(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn les_jours_se_calculent_depuis_celui_de_l_etablissement() {
        // Lundi 28 décembre 2026.
        let lundi = jour(2026, 12, 28);
        assert_eq!(date_de(Jour::Demain, lundi), Some(jour(2026, 12, 29)));
        assert_eq!(date_de(Jour::Semaine(1), lundi), Some(jour(2027, 1, 4)));
        assert_eq!(date_de(Jour::Semaine(5), lundi), Some(jour(2027, 1, 1)));
        assert_eq!(
            date_de(Jour::Quantieme(30), lundi),
            Some(jour(2026, 12, 30))
        );
        assert_eq!(date_de(Jour::Quantieme(3), lundi), Some(jour(2027, 1, 3)));
        assert_eq!(
            date_de(Jour::Date(15, 3), lundi),
            Some(jour(2027, 3, 15)),
            "le mois dit est respecté"
        );
        // « Du lundi au vendredi », dit un mercredi.
        assert_eq!(
            periode_de(
                Some(Jour::Semaine(1)),
                Some(Jour::Semaine(5)),
                jour(2026, 12, 30)
            ),
            (Some(jour(2027, 1, 4)), Some(jour(2027, 1, 8)))
        );
    }
}
