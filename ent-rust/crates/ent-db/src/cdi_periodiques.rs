//! Socle 45 (CDI), lot BIB5 : périodiques, abonnements et bulletinage (`45_CDI.md` §8.5, CDI-238, CDI-239).
//! Un abonnement se renouvelle par décision, jamais tacitement ; le désherbage des anciens numéros n'est que proposé.

use chrono::{Days, Months, NaiveDate};
use domain_eleve::horloge::jour_paris;
use ent_auth::Action;
use ent_types::cdi_periodiques::*;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::cdi::{AuteurSaisi, CreerAutorite, CreerExemplaires, NoticeSaisie};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Un numéro est signalé manquant passé ce délai après la date prévue (§8.5).
const JOURS_DE_GRACE: u64 = 10;
/// Une période d'abonnement ne dépasse pas trois ans.
const DUREE_MAX_JOURS: i64 = 1100;
const NUMEROS_MAX: u32 = 200;

fn conflit(m: &'static str) -> EntDbError {
    refus(RefusMetier::Conflit, m)
}

/// Dates des numéros attendus, calculées depuis la première (les fins de mois ne dérivent pas).
fn dates_attendues(periodicite: &str, premier: NaiveDate, au: NaiveDate) -> Vec<NaiveDate> {
    let mut v = Vec::new();
    for i in 0..NUMEROS_MAX {
        let d = match periodicite {
            "hebdomadaire" => premier.checked_add_days(Days::new(u64::from(i) * 7)),
            "bimensuel" => premier
                .checked_add_months(Months::new(i / 2))
                .and_then(|d| d.checked_add_days(Days::new(u64::from(i % 2) * 15))),
            "mensuel" => premier.checked_add_months(Months::new(i)),
            "bimestriel" => premier.checked_add_months(Months::new(i * 2)),
            "trimestriel" => premier.checked_add_months(Months::new(i * 3)),
            "semestriel" => premier.checked_add_months(Months::new(i * 6)),
            "annuel" => premier.checked_add_months(Months::new(i * 12)),
            _ => None,
        };
        match d {
            Some(d) if d <= au => v.push(d),
            _ => break,
        }
    }
    v
}

fn en_retard(etat: &str, date_prevue: NaiveDate, jour: NaiveDate) -> bool {
    etat == "attendu" && date_prevue.checked_add_days(Days::new(JOURS_DE_GRACE)).is_some_and(|limite| limite < jour)
}

/// Nouvel état d'un numéro, ou pourquoi le geste est refusé.
fn transition(etat: &str, action: &str, date_prevue: NaiveDate, jour: NaiveDate) -> Result<&'static str, &'static str> {
    match (etat, action) {
        ("attendu" | "manquant" | "reclame", "recu") => Ok("recu"),
        ("attendu", "manquant") if date_prevue <= jour => Ok("manquant"),
        ("reclame", "manquant") => Ok("manquant"),
        ("attendu", "reclame") if date_prevue < jour => Ok("reclame"),
        ("manquant" | "reclame", "reclame") => Ok("reclame"),
        ("recu" | "manquant", "attendu") => Ok("attendu"),
        ("attendu", "manquant" | "reclame") => Err("ce numéro n'est pas encore dû"),
        ("recu", "recu") => Err("ce numéro est déjà reçu"),
        _ => Err("ce geste n'est pas possible sur ce numéro"),
    }
}

const SELECT_ABONNEMENT: &str = "SELECT a.id, a.notice_id, n.titre, a.fournisseur, a.du, a.au, a.periodicite, a.cout_centimes,
        a.conservation_mois, a.decision,
        (SELECT count(*) FROM ent_cdi_numero u WHERE u.etablissement_id = a.etablissement_id AND u.abonnement_id = a.id
            AND u.etat = 'attendu' AND u.date_prevue < $2::date - 10),
        (SELECT count(*) FROM ent_cdi_numero u WHERE u.etablissement_id = a.etablissement_id AND u.abonnement_id = a.id
            AND u.etat IN ('manquant', 'reclame'))
   FROM ent_cdi_abonnement a
   JOIN ent_cdi_notice n ON n.etablissement_id = a.etablissement_id AND n.id = a.notice_id
  WHERE a.etablissement_id = $1";

fn abonnement(r: &sqlx::postgres::PgRow, jour: NaiveDate) -> AbonnementCdiDto {
    let au: NaiveDate = r.get(5);
    let decision: Option<String> = r.get(9);
    AbonnementCdiDto {
        id: r.get(0),
        notice_id: r.get(1),
        titre: r.get(2),
        fournisseur: r.get(3),
        du: r.get(4),
        au,
        periodicite: r.get(6),
        cout_centimes: r.get(7),
        conservation_mois: r.get(8),
        a_decider: decision.is_none() && (au - jour).num_days() <= 60,
        decision,
        en_retard: r.get(10),
        manquants: r.get(11),
    }
}

const SELECT_NUMERO: &str = "SELECT u.id, u.abonnement_id, n.titre, a.fournisseur, u.libelle, u.date_prevue, u.etat, u.recu_le,
        u.reclame_le, u.nb_reclamations, x.code_barres,
        COALESCE(u.etat = 'recu' AND x.statut IN ('disponible', 'exclu_pret')
                 AND u.recu_le < ($2::date - make_interval(months => a.conservation_mois))::date, false)
   FROM ent_cdi_numero u
   JOIN ent_cdi_abonnement a ON a.etablissement_id = u.etablissement_id AND a.id = u.abonnement_id
   JOIN ent_cdi_notice n ON n.etablissement_id = a.etablissement_id AND n.id = a.notice_id
   LEFT JOIN LATERAL (SELECT e.code_barres, e.statut FROM ent_exemplaire e
                       WHERE e.etablissement_id = u.etablissement_id AND e.notice_id = u.numero_notice_id
                       ORDER BY e.code_barres LIMIT 1) x ON true
  WHERE u.etablissement_id = $1";

fn numero(r: &sqlx::postgres::PgRow, jour: NaiveDate) -> NumeroCdiDto {
    let date_prevue: NaiveDate = r.get(5);
    let etat: String = r.get(6);
    NumeroCdiDto {
        id: r.get(0),
        abonnement_id: r.get(1),
        titre: r.get(2),
        fournisseur: r.get(3),
        libelle: r.get(4),
        date_prevue,
        en_retard: en_retard(&etat, date_prevue, jour),
        etat,
        recu_le: r.get(7),
        reclame_le: r.get(8),
        nb_reclamations: r.get(9),
        code_barres: r.get(10),
        a_desherber: r.get(11),
    }
}

async fn numero_tx(c: &mut PgConnection, etab: Uuid, id: Uuid, jour: NaiveDate) -> Result<NumeroCdiDto, EntDbError> {
    let r = sqlx::query(&format!("{SELECT_NUMERO} AND u.id = $3"))
        .bind(etab)
        .bind(jour)
        .bind(id)
        .fetch_optional(c)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
    Ok(numero(&r, jour))
}

/// Pose les numéros attendus d'un abonnement ; un libellé déjà pris n'est pas doublé.
async fn poser_numeros(c: &mut PgConnection, etab: Uuid, abo: Uuid, dates: &[NaiveDate], premier_numero: Option<i32>, acteur: Uuid) -> Result<(), EntDbError> {
    for (rang, d) in (0_i32..).zip(dates) {
        let libelle = match premier_numero {
            Some(n) => format!("n° {}", n.saturating_add(rang)),
            None => format!("n° du {}", d.format("%d/%m/%Y")),
        };
        sqlx::query(
            "INSERT INTO ent_cdi_numero (id, etablissement_id, abonnement_id, libelle, date_prevue, cree_par, modifie_par)
             VALUES ($1,$2,$3,$4,$5,$6,$6) ON CONFLICT (etablissement_id, abonnement_id, libelle) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(abo)
        .bind(libelle)
        .bind(d)
        .bind(acteur)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    Ok(())
}

async fn chevauche(c: &mut PgConnection, etab: Uuid, notice: Uuid, du: NaiveDate, au: NaiveDate) -> Result<bool, EntDbError> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_cdi_abonnement WHERE etablissement_id = $1 AND notice_id = $2 AND du <= $4 AND au >= $3)")
        .bind(etab)
        .bind(notice)
        .bind(du)
        .bind(au)
        .fetch_one(c)
        .await
        .map_err(db)
}

impl PgEnt {
    pub async fn cdi_abonnements_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<AbonnementCdiDto>, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiExemplaires).await?;
        let jour = jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = sqlx::query(&format!("{SELECT_ABONNEMENT} ORDER BY n.titre, a.du DESC LIMIT 300"))
            .bind(etab)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.iter().map(|r| abonnement(r, jour)).collect())
    }

    pub async fn cdi_abonnement_creer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, a: NouvelAbonnementCdi) -> Result<AbonnementCdiDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiCataloguer).await?;
        let fournisseur = a.fournisseur.as_deref().map(str::trim).filter(|s| !s.is_empty());
        if fournisseur.is_some_and(|f| !texte_ligne(f, 1, 200)) {
            return Err(conflit("fournisseur : 200 caractères au plus sur une ligne"));
        }
        if !PERIODICITES.iter().any(|(c, _)| *c == a.periodicite) {
            return Err(conflit("périodicité inconnue"));
        }
        if a.au <= a.du || (a.au - a.du).num_days() > DUREE_MAX_JOURS {
            return Err(conflit("période d'abonnement : la fin suit le début, trois ans au plus"));
        }
        let premier = a.premier_le.unwrap_or(a.du);
        if premier < a.du || premier > a.au {
            return Err(conflit("le premier numéro doit tomber dans la période"));
        }
        if a.premier_numero.is_some_and(|n| !(0..=1_000_000).contains(&n)) {
            return Err(conflit("numéro du premier fascicule invalide"));
        }
        if a.cout_centimes.is_some_and(|c| c < 0) {
            return Err(conflit("coût négatif"));
        }
        if !(1..=120).contains(&a.conservation_mois) {
            return Err(conflit("conservation : de 1 à 120 mois"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // La notice verrouillée : deux saisies simultanées ne créent pas deux abonnements sur la même période.
        let notice = sqlx::query("SELECT nature_code, etat FROM ent_cdi_notice WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(a.notice_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if notice.get::<String, _>(0) != "periodique" || notice.get::<String, _>(1) != "active" {
            return Err(conflit("un abonnement porte sur la notice active d'un périodique"));
        }
        if chevauche(&mut tx, etab, a.notice_id, a.du, a.au).await? {
            return Err(conflit("ce titre a déjà un abonnement sur cette période"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cdi_abonnement (id, etablissement_id, notice_id, fournisseur, du, au, periodicite, cout_centimes, conservation_mois, cree_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
        )
        .bind(id)
        .bind(etab)
        .bind(a.notice_id)
        .bind(fournisseur)
        .bind(a.du)
        .bind(a.au)
        .bind(&a.periodicite)
        .bind(a.cout_centimes)
        .bind(a.conservation_mois)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        poser_numeros(&mut tx, etab, id, &dates_attendues(&a.periodicite, premier, a.au), a.premier_numero, acteur).await?;
        let jour = jour_paris();
        let r = sqlx::query(&format!("{SELECT_ABONNEMENT} AND a.id = $3")).bind(etab).bind(jour).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
        let v = abonnement(&r, jour);
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Renouveler crée la période suivante (et ses numéros attendus) ; ne pas renouveler le note seulement.
    pub async fn cdi_abonnement_decider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        d: DecisionAbonnementCdi,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiCataloguer).await?;
        if d.cout_centimes.is_some_and(|c| c < 0) {
            return Err(conflit("coût négatif"));
        }
        let jour = jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = sqlx::query(
            "SELECT notice_id, fournisseur, au, periodicite, cout_centimes, conservation_mois, decision
               FROM ent_cdi_abonnement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if a.get::<Option<String>, _>(6).is_some() {
            return Err(conflit("la suite de cet abonnement est déjà décidée"));
        }
        if d.renouveler {
            let notice: Uuid = a.get(0);
            let periodicite: String = a.get(3);
            let du = a.get::<NaiveDate, _>(2).succ_opt().ok_or_else(|| conflit("date invalide"))?;
            let au = d.au.ok_or_else(|| conflit("indiquez la fin de la nouvelle période"))?;
            if au <= du || (au - du).num_days() > DUREE_MAX_JOURS {
                return Err(conflit("période d'abonnement : la fin suit le début, trois ans au plus"));
            }
            if chevauche(&mut tx, etab, notice, du, au).await? {
                return Err(conflit("ce titre a déjà un abonnement sur cette période"));
            }
            let neuf = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_cdi_abonnement (id, etablissement_id, notice_id, fournisseur, du, au, periodicite, cout_centimes, conservation_mois, cree_par)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
            )
            .bind(neuf)
            .bind(etab)
            .bind(notice)
            .bind(a.get::<Option<String>, _>(1))
            .bind(du)
            .bind(au)
            .bind(&periodicite)
            .bind(d.cout_centimes.or_else(|| a.get::<Option<i64>, _>(4)))
            .bind(a.get::<i32, _>(5))
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            poser_numeros(&mut tx, etab, neuf, &dates_attendues(&periodicite, du, au), None, acteur).await?;
        }
        sqlx::query("UPDATE ent_cdi_abonnement SET decision = $3, decide_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(if d.renouveler { "renouvele" } else { "non_renouvele" })
            .bind(jour)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn cdi_numeros_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, abonnement_id: Uuid) -> Result<Vec<NumeroCdiDto>, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiExemplaires).await?;
        let jour = jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = sqlx::query(&format!("{SELECT_NUMERO} AND u.abonnement_id = $3 ORDER BY u.date_prevue, u.libelle LIMIT 500"))
            .bind(etab)
            .bind(jour)
            .bind(abonnement_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.iter().map(|r| numero(r, jour)).collect())
    }

    /// À traiter : les numéros en retard de plus de dix jours, les manquants et les réclamés, tous titres confondus.
    pub async fn cdi_numeros_a_traiter_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<NumeroCdiDto>, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiExemplaires).await?;
        let jour = jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = sqlx::query(&format!(
            "{SELECT_NUMERO} AND (u.etat IN ('manquant', 'reclame') OR (u.etat = 'attendu' AND u.date_prevue < $2::date - 10))
             ORDER BY n.titre, u.date_prevue LIMIT 500"
        ))
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.iter().map(|r| numero(r, jour)).collect())
    }

    /// Un numéro hors calendrier (hors-série, périodicité irrégulière).
    pub async fn cdi_numero_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        abonnement_id: Uuid,
        n: AjoutNumeroCdi,
    ) -> Result<NumeroCdiDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiExemplaires).await?;
        let libelle = n.libelle.trim();
        if !texte_ligne(libelle, 1, 120) {
            return Err(conflit("désignation du numéro : 1 à 120 caractères sur une ligne"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let connu: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_cdi_abonnement WHERE etablissement_id = $1 AND id = $2)")
            .bind(etab)
            .bind(abonnement_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !connu {
            return Err(introuvable());
        }
        let id = Uuid::new_v4();
        let pose = sqlx::query(
            "INSERT INTO ent_cdi_numero (id, etablissement_id, abonnement_id, libelle, date_prevue, cree_par, modifie_par)
             VALUES ($1,$2,$3,$4,$5,$6,$6) ON CONFLICT (etablissement_id, abonnement_id, libelle) DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(abonnement_id)
        .bind(libelle)
        .bind(n.date_prevue)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if pose.rows_affected() == 0 {
            return Err(conflit("ce numéro figure déjà dans cet abonnement"));
        }
        let v = numero_tx(&mut tx, etab, id, jour_paris()).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// CDI-239 : bulletiner un numéro. À la réception, un rayon choisi crée la notice du numéro et son exemplaire.
    pub async fn cdi_numero_bulletiner_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        b: BulletinageCdi,
    ) -> Result<ResultatBulletinageCdi, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiExemplaires).await?;
        let rayon = b.localisation_id.filter(|_| b.action == "recu");
        if rayon.is_some() {
            // Vérifié avant d'écrire : la réception ne reste pas à moitié faite faute de droit.
            self.pret_exiger(etab, acteur, role, Action::CdiCataloguer).await?;
        }
        let jour = jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let u = sqlx::query(
            "SELECT u.etat, u.date_prevue, u.numero_notice_id, u.libelle, n.id, n.titre, n.issn
               FROM ent_cdi_numero u
               JOIN ent_cdi_abonnement a ON a.etablissement_id = u.etablissement_id AND a.id = u.abonnement_id
               JOIN ent_cdi_notice n ON n.etablissement_id = a.etablissement_id AND n.id = a.notice_id
              WHERE u.etablissement_id = $1 AND u.id = $2 FOR UPDATE OF u",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let avant: String = u.get(0);
        let fiche: Option<Uuid> = u.get(2);
        let apres = transition(&avant, &b.action, u.get(1), jour).map_err(conflit)?;
        if apres == "attendu" && fiche.is_some() {
            return Err(conflit("ce numéro est déjà au fonds : retirez son exemplaire depuis sa fiche"));
        }
        sqlx::query(
            "UPDATE ent_cdi_numero SET etat = $3,
                    recu_le = CASE WHEN $3 = 'recu' THEN $4::date ELSE NULL END,
                    reclame_le = CASE WHEN $3 = 'reclame' THEN $4::date ELSE reclame_le END,
                    nb_reclamations = nb_reclamations + CASE WHEN $3 = 'reclame' THEN 1 ELSE 0 END,
                    modifie_le = now(), modifie_par = $5
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(apres)
        .bind(jour)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;

        let mut avertissement = None;
        if let (Some(localisation_id), None) = (rayon, fiche) {
            let titre = format!("{} — {}", u.get::<String, _>(5), u.get::<String, _>(3));
            let parent: Uuid = u.get(4);
            if let Err(e) = self.cdi_numero_mettre_au_fonds(etab, acteur, role, id, parent, titre, u.get(6), localisation_id, jour).await {
                match e {
                    EntDbError::Refus(..) | EntDbError::Domain(_) => {
                        avertissement = Some(format!("Numéro reçu, mais il n'a pas été mis au fonds : {e}"));
                    }
                    autre => return Err(autre),
                }
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = numero_tx(&mut tx, etab, id, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(ResultatBulletinageCdi { numero: v, avertissement })
    }

    #[allow(clippy::too_many_arguments)]
    async fn cdi_numero_mettre_au_fonds(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        numero_id: Uuid,
        parent: Uuid,
        titre: String,
        issn: Option<String>,
        localisation_id: Uuid,
        jour: NaiveDate,
    ) -> Result<(), EntDbError> {
        let saisie = NoticeSaisie {
            nature: "numero".into(),
            titre: titre.chars().take(500).collect(),
            sous_titre: None,
            serie_id: None,
            rang_serie: None,
            editeur: None,
            collection: None,
            annee: None,
            isbn: None,
            issn,
            langue: None,
            pages: None,
            niveau: None,
            genre_code: None,
            resume: None,
            cote: None,
            adaptation: None,
            avertissement: None,
            lien_ressource: None,
            origine: None,
            date_parution: Some(jour),
            auteurs: vec![],
            sujets: vec![],
            // Deux périodes d'un même titre peuvent reprendre la même désignation : ce n'est pas un doublon de saisie.
            confirmer_doublon: true,
            version: None,
        };
        let notice = self.cdi_notice_creer_for_actor(etab, acteur, role, saisie).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE ent_cdi_notice SET parent_notice_id = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(notice.id)
            .bind(parent)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("UPDATE ent_cdi_numero SET numero_notice_id = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(numero_id)
            .bind(notice.id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.cdi_exemplaires_creer_for_actor(
            etab,
            acteur,
            role,
            CreerExemplaires {
                notice_id: notice.id,
                nombre: 1,
                localisation_id,
                etat: Some("neuf".into()),
                acquisition_mode: Some("abonnement".into()),
                acquis_le: Some(jour),
                prix_centimes: None,
                cote: None,
                code_barres: None,
            },
        )
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(a: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, d).expect("date")
    }

    #[test]
    fn le_calendrier_des_numeros() {
        assert_eq!(dates_attendues("mensuel", j(2026, 1, 31), j(2026, 3, 31)), [j(2026, 1, 31), j(2026, 2, 28), j(2026, 3, 31)]);
        assert_eq!(dates_attendues("hebdomadaire", j(2026, 9, 1), j(2026, 9, 15)).len(), 3);
        assert_eq!(dates_attendues("bimensuel", j(2026, 9, 1), j(2026, 10, 1)), [j(2026, 9, 1), j(2026, 9, 16), j(2026, 10, 1)]);
        assert!(dates_attendues("irregulier", j(2026, 9, 1), j(2027, 9, 1)).is_empty());
        assert_eq!(dates_attendues("hebdomadaire", j(2000, 1, 1), j(2100, 1, 1)).len(), 200);
    }

    #[test]
    fn les_gestes_de_bulletinage() {
        let jour = j(2026, 10, 1);
        assert_eq!(transition("attendu", "recu", j(2026, 11, 1), jour), Ok("recu"));
        assert!(transition("attendu", "reclame", j(2026, 11, 1), jour).is_err());
        assert!(transition("recu", "recu", jour, jour).is_err());
        assert!(transition("recu", "manquant", jour, jour).is_err());
        assert_eq!(transition("manquant", "reclame", jour, jour), Ok("reclame"));
        assert!(!en_retard("attendu", j(2026, 9, 21), jour), "dix jours de grâce");
        assert!(en_retard("attendu", j(2026, 9, 20), jour));
    }
}

// ---- BIB5 : dépouillement des articles ---------------------------------------------------------------------------

impl PgEnt {
    /// Notice du numéro reçu (il faut qu'il soit au fonds).
    async fn cdi_numero_notice(&self, etab: Uuid, numero: Uuid) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n: Option<Option<Uuid>> = sqlx::query_scalar(
            "SELECT numero_notice_id FROM ent_cdi_numero WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(numero)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        n.ok_or_else(introuvable)?
            .ok_or_else(|| conflit("recevez d'abord ce numéro dans un rayon pour le dépouiller"))
    }

    pub async fn cdi_articles_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        numero: Uuid,
    ) -> Result<Vec<ArticleCdiDto>, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiLire).await?;
        let parent = self.cdi_numero_notice(etab, numero).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = sqlx::query(
            "SELECT n.id, n.titre,
                    COALESCE((SELECT string_agg(concat_ws(' ', a.prenom, a.nom), ', ' ORDER BY a.nom)
                       FROM ent_cdi_notice_auteur x JOIN ent_cdi_autorite a
                         ON a.etablissement_id = x.etablissement_id AND a.id = x.autorite_id
                      WHERE x.etablissement_id = $1 AND x.notice_id = n.id), ''), n.resume
               FROM ent_cdi_notice n
              WHERE n.etablissement_id = $1 AND n.parent_notice_id = $2 AND n.nature_code = 'article' AND n.etat = 'active'
              ORDER BY n.cree_le LIMIT 200",
        )
        .bind(etab)
        .bind(parent)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.iter()
            .map(|r| ArticleCdiDto { notice_id: r.get(0), titre: r.get(1), auteurs: r.get(2), resume: r.get(3) })
            .collect())
    }

    pub async fn cdi_article_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        numero: Uuid,
        b: &ArticleCdiBody,
    ) -> Result<Uuid, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiCataloguer).await?;
        let parent = self.cdi_numero_notice(etab, numero).await?;
        let mut auteurs = Vec::new();
        if let Some(nom) = b.auteur_nom.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
            let prenom = b.auteur_prenom.as_deref().map(str::trim).filter(|p| !p.is_empty()).map(str::to_string);
            let a = self
                .cdi_autorite_creer_for_actor(etab, acteur, role, CreerAutorite { nom: nom.to_string(), prenom })
                .await?;
            auteurs.push(AuteurSaisi { autorite_id: a.id, role: "auteur".into() });
        }
        let saisie = NoticeSaisie {
            nature: "article".into(),
            titre: b.titre.trim().to_string(),
            sous_titre: None,
            serie_id: None,
            rang_serie: None,
            editeur: None,
            collection: None,
            annee: None,
            isbn: None,
            issn: None,
            langue: None,
            pages: None,
            niveau: None,
            genre_code: None,
            resume: b.resume.as_deref().map(str::trim).filter(|r| !r.is_empty()).map(str::to_string),
            cote: None,
            adaptation: None,
            avertissement: None,
            lien_ressource: None,
            origine: None,
            date_parution: None,
            auteurs,
            sujets: vec![],
            // Un même titre d'article revient d'un numéro à l'autre (rubriques) : ce n'est pas un doublon.
            confirmer_doublon: true,
            version: None,
        };
        let notice = self.cdi_notice_creer_for_actor(etab, acteur, role, saisie).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE ent_cdi_notice SET parent_notice_id = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(notice.id)
            .bind(parent)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(notice.id)
    }
}
