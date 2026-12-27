//! Socle 49 (paie), RH17 : le serveur produit la DSN à partir des bulletins **validés** et des dossiers, la contrôle avec
//! `ent-dsn`, la conserve scellée et la rend. Le dépôt sur net-entreprises reste manuel.
//!
//! Rien n'est enregistré tant qu'une donnée manque : la liste complète est rendue, avec l'endroit où la saisir.

use crate::champs_chiffres::ChampsSensibles;
use crate::internat_nuit::{db, refus};
use crate::paie_dsn::PieceDsn;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use ent_auth::Action;
use ent_dsn::assemblage as asm;
use ent_dsn::{Date, Evenement};
use ent_paie::types as paie;
use ent_types::paie_dsn::*;
use ent_types::paie_rh::{AnomalieDsnBody, EnregistrerDsnBody};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

const T_FICHIER: &str = "ent_dsn_fichier";

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

fn d(x: NaiveDate) -> Result<Date, EntDbError> {
    Date::new(x.year(), x.month() as u8, x.day() as u8)
        .ok_or_else(|| refus("date hors de la plage admise"))
}

fn manques_dto(m: Vec<asm::Manque>) -> Vec<ManqueDsnDto> {
    m.into_iter()
        .map(|x| ManqueDsnDto {
            qui: x.qui,
            quoi: x.quoi,
            ou: x.ou,
        })
        .collect()
}

/// Lit les saisies et l'employeur.
async fn employeur_de(
    conn: &mut PgConnection,
    etab: Uuid,
    employeur: Uuid,
) -> Result<(asm::Employeur, ParametresDsnDto), EntDbError> {
    let e: (String, String, Option<String>) = sqlx::query_as(
        "SELECT raison_sociale, siret, idcc FROM ent_rh_employeur WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(employeur)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    let mut p = ParametresDsnDto {
        employeur_id: employeur,
        ..Default::default()
    };
    if let Some(r) = sqlx::query(
        "SELECT * FROM ent_dsn_employeur WHERE etablissement_id = $1 AND employeur_id = $2",
    )
    .bind(etab)
    .bind(employeur)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    {
        let t = |c: &str| -> Result<String, EntDbError> { r.try_get(c).map_err(db) };
        p.emetteur_siret = t("emetteur_siret")?;
        p.emetteur_raison_sociale = t("emetteur_raison_sociale")?;
        p.voie = t("voie")?;
        p.code_postal = t("code_postal")?;
        p.localite = t("localite")?;
        p.contact_civilite = t("contact_civilite")?;
        p.contact_nom = t("contact_nom")?;
        p.contact_courriel = t("contact_courriel")?;
        p.siege_nic = t("siege_nic")?;
        p.code_apen = t("code_apen")?;
        p.champ_declaration = t("champ_declaration")?;
        p.pas_type_taux = t("pas_type_taux")?;
        p.regime_maladie = t("regime_maladie")?;
        p.regime_vieillesse = t("regime_vieillesse")?;
        p.urssaf = t("urssaf")?;
        p.retraite = t("retraite")?;
        p.prevoyance = t("prevoyance")?;
        p.mutuelle = t("mutuelle")?;
    }
    let codes: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT rubrique, code, famille FROM ent_dsn_code WHERE etablissement_id = $1 AND employeur_id = $2 ORDER BY rubrique",
    )
    .bind(etab)
    .bind(employeur)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    p.codes = codes
        .iter()
        .map(|(rubrique, code, famille)| CodeDsnDto {
            rubrique: rubrique.clone(),
            code: code.clone(),
            famille: famille.clone(),
        })
        .collect();
    let a = asm::Employeur {
        raison_sociale: e.0,
        siret: e.1,
        idcc: e.2.unwrap_or_default(),
        emetteur_siret: p.emetteur_siret.clone(),
        emetteur_raison_sociale: p.emetteur_raison_sociale.clone(),
        voie: p.voie.clone(),
        code_postal: p.code_postal.clone(),
        localite: p.localite.clone(),
        contact_civilite: p.contact_civilite.clone(),
        contact_nom: p.contact_nom.clone(),
        contact_courriel: p.contact_courriel.clone(),
        siege_nic: p.siege_nic.clone(),
        code_apen: p.code_apen.clone(),
        champ_declaration: p.champ_declaration.clone(),
        pas_type_taux: p.pas_type_taux.clone(),
        regime_maladie: p.regime_maladie.clone(),
        regime_vieillesse: p.regime_vieillesse.clone(),
        organismes: [
            ("urssaf", &p.urssaf),
            ("retraite", &p.retraite),
            ("prevoyance", &p.prevoyance),
            ("mutuelle", &p.mutuelle),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect(),
        codes,
    };
    Ok((a, p))
}

/// Dossier d'un salarié et ses saisies DSN ; le NIR n'est déchiffré que si `avec_nir`.
async fn salarie_de(
    conn: &mut PgConnection,
    etab: Uuid,
    salarie: Uuid,
    contrat: Option<Uuid>,
) -> Result<(asm::Salarie, SalarieDsnDto), EntDbError> {
    let r = sqlx::query(
        "SELECT s.matricule, s.nir_chiffre, p.nom, COALESCE(p.prenom, '') AS prenom, \
                COALESCE(x.sexe, '') AS sexe, x.date_naissance, COALESCE(x.lieu_naissance, '') AS lieu_naissance, \
                COALESCE(x.voie, '') AS voie, COALESCE(x.code_postal, '') AS code_postal, COALESCE(x.localite, '') AS localite, \
                COALESCE(x.nature_contrat, '') AS nature_contrat, COALESCE(x.statut_conventionnel, '') AS statut_conventionnel, \
                COALESCE(x.statut_retraite, '') AS statut_retraite, COALESCE(x.pcs, '') AS pcs, \
                COALESCE(x.libelle_emploi, '') AS libelle_emploi \
           FROM ent_rh_salarie s \
           JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
           LEFT JOIN ent_dsn_salarie x ON x.etablissement_id = s.etablissement_id AND x.salarie_id = s.id \
          WHERE s.etablissement_id = $1 AND s.id = $2",
    )
    .bind(etab)
    .bind(salarie)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    let t = |c: &str| -> Result<String, EntDbError> { r.try_get(c).map_err(db) };
    let nom = t("nom")?;
    let prenom = t("prenom")?;
    let naissance: Option<NaiveDate> = r.try_get("date_naissance").map_err(db)?;
    let dto = SalarieDsnDto {
        salarie_id: salarie,
        nom: format!("{prenom} {nom} ({})", t("matricule")?),
        sexe: t("sexe")?,
        date_naissance: naissance,
        lieu_naissance: t("lieu_naissance")?,
        voie: t("voie")?,
        code_postal: t("code_postal")?,
        localite: t("localite")?,
        nature_contrat: t("nature_contrat")?,
        statut_conventionnel: t("statut_conventionnel")?,
        statut_retraite: t("statut_retraite")?,
        pcs: t("pcs")?,
        libelle_emploi: t("libelle_emploi")?,
    };
    let scelle = t("nir_chiffre")?;
    let nir = ChampsSensibles::depuis_env()
        .ouvrir("ent_rh_salarie", "nir_chiffre", salarie, &scelle)
        .map_err(EntDbError::Domain)?;
    // Le contrat demandé, sinon le plus récent contrat signé.
    #[allow(clippy::type_complexity)]
    let k: Option<(Uuid, String, NaiveDate, Option<NaiveDate>, Option<NaiveDate>, i32, Option<i32>)> = sqlx::query_as(
        "SELECT id, type_contrat, du, au, fin_le, quotite_bps, duree_hebdo_minutes FROM ent_rh_contrat \
         WHERE etablissement_id = $1 AND salarie_id = $2 AND etat IN ('signe', 'en_cours', 'rompu', 'termine') \
           AND ($3::uuid IS NULL OR id = $3) ORDER BY du DESC LIMIT 1",
    )
    .bind(etab)
    .bind(salarie)
    .bind(contrat)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let mut a = asm::Salarie {
        qui: dto.nom.clone(),
        nom,
        prenoms: prenom,
        nir: nir.chars().filter(|c| !c.is_whitespace()).collect(),
        sexe: dto.sexe.clone(),
        naissance: naissance.map(d).transpose()?,
        lieu_naissance: dto.lieu_naissance.clone(),
        voie: dto.voie.clone(),
        code_postal: dto.code_postal.clone(),
        localite: dto.localite.clone(),
        nature_contrat: dto.nature_contrat.clone(),
        statut_conventionnel: dto.statut_conventionnel.clone(),
        statut_retraite: dto.statut_retraite.clone(),
        pcs: dto.pcs.clone(),
        libelle_emploi: dto.libelle_emploi.clone(),
        ..Default::default()
    };
    if let Some((id, type_contrat, du, au, fin_le, quotite, hebdo)) = k {
        a.contrat_numero = format!("C{}", &id.simple().to_string()[..12]);
        a.contrat_type = type_contrat;
        a.contrat_debut = Some(d(du)?);
        a.contrat_fin = [au, fin_le]
            .into_iter()
            .flatten()
            .min()
            .map(d)
            .transpose()?;
        a.heures_centiemes = match hebdo {
            Some(m) => i64::from(m) * 100 * 52 / (12 * 60),
            None => 15_167 * i64::from(quotite) / 10_000,
        };
    }
    Ok((a, dto))
}

/// Les bulletins du calcul **validé** du mois, tels qu'enregistrés (aucun recalcul).
async fn bulletins_valides(
    conn: &mut PgConnection,
    etab: Uuid,
    employeur: Uuid,
    annee: i32,
    mois: i32,
) -> Result<Vec<(Uuid, Uuid, paie::Bulletin)>, EntDbError> {
    let l = sqlx::query(
        "SELECT b.* FROM ent_paie_bulletin b JOIN ent_paie_calcul k \
           ON k.etablissement_id = b.etablissement_id AND k.id = b.calcul_id \
         WHERE b.etablissement_id = $1 AND k.employeur_id = $2 AND k.annee = $3 AND k.mois = $4 AND k.etat = 'valide' \
         ORDER BY b.numero",
    )
    .bind(etab)
    .bind(employeur)
    .bind(annee)
    .bind(mois)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut v = Vec::new();
    for r in l {
        let g = |c: &str| -> Result<i64, EntDbError> { r.try_get(c).map_err(db) };
        let id: Uuid = r.try_get("id").map_err(db)?;
        let salarie: Uuid = r.try_get("salarie_id").map_err(db)?;
        let contrat: Uuid = r.try_get("contrat_id").map_err(db)?;
        type L = (i64, String, String, i64, Option<i64>, Option<i64>, i64, i64);
        let lignes: Vec<L> = sqlx::query_as(
            "SELECT ordre, rubrique, nature, base_centimes, taux_sal_pm, taux_pat_pm, montant_sal_centimes, \
             montant_pat_centimes FROM ent_paie_bulletin_ligne WHERE etablissement_id = $1 AND bulletin_id = $2 \
             ORDER BY ordre, rubrique",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let lignes = lignes
            .into_iter()
            .map(
                |(ordre, rubrique, nature, base, ts, tp, sal, pat)| paie::Ligne {
                    ordre: u32::try_from(ordre).unwrap_or(0),
                    rubrique,
                    nature: match nature.as_str() {
                        "cotisation" => paie::Nature::Cotisation,
                        "reduction" => paie::Nature::Reduction,
                        "non_soumis" => paie::Nature::NonSoumis,
                        "retenue" => paie::Nature::Retenue,
                        _ => paie::Nature::Gain,
                    },
                    base_centimes: base,
                    taux_sal_pm: ts,
                    taux_pat_pm: tp,
                    montant_sal_centimes: sal,
                    montant_pat_centimes: pat,
                },
            )
            .collect();
        let population: String = r.try_get("population").map_err(db)?;
        v.push((
            salarie,
            contrat,
            paie::Bulletin {
                salarie: salarie.to_string(),
                periode: paie::Periode {
                    annee,
                    mois: mois as u32,
                },
                population: match population.as_str() {
                    "cadre" => paie::Population::Cadre,
                    "apprenti" => paie::Population::Apprenti,
                    "stagiaire" => paie::Population::StagiaireGratifie,
                    _ => paie::Population::NonCadre,
                },
                lignes,
                brut_centimes: g("brut_centimes")?,
                non_soumis_centimes: g("non_soumis_centimes")?,
                assiette_plafonnee_centimes: g("assiette_plafonnee_centimes")?,
                total_cotisations_sal_centimes: g("total_cotisations_sal_centimes")?,
                total_cotisations_pat_centimes: g("total_cotisations_pat_centimes")?,
                csg_crds_assiette_centimes: g("csg_crds_assiette_centimes")?,
                net_social_centimes: g("net_social_centimes")?,
                net_imposable_centimes: g("net_imposable_centimes")?,
                pas_base_centimes: g("pas_base_centimes")?,
                pas_taux_pm: g("pas_taux_pm")?,
                pas_centimes: g("pas_centimes")?,
                net_avant_pas_centimes: g("net_avant_pas_centimes")?,
                net_a_payer_centimes: g("net_a_payer_centimes")?,
                cout_employeur_centimes: g("cout_employeur_centimes")?,
                heures_remunerees_centiemes: g("heures_remunerees_centiemes")?,
                references: Vec::new(),
                cumuls: paie::Cumuls::vides(annee),
                empreinte: r.try_get("empreinte").map_err(db)?,
            },
        ));
    }
    Ok(v)
}

fn cadrage(
    annee: i32,
    mois: u32,
    reel: bool,
    ordre: i32,
    jour: NaiveDate,
) -> Result<asm::Cadrage, EntDbError> {
    Ok(asm::Cadrage {
        norme: if annee >= 2027 {
            ent_dsn::Norme::P27V01
        } else {
            ent_dsn::Norme::P26V01
        },
        envoi: if reel {
            ent_dsn::Envoi::Reel
        } else {
            ent_dsn::Envoi::Test
        },
        annee,
        mois: mois as u8,
        ordre: ordre as u8,
        date_constitution: d(jour)?,
        version_logiciel: env!("CARGO_PKG_VERSION").to_string(),
    })
}

struct Dossiers {
    employeur: asm::Employeur,
    parametres: ParametresDsnDto,
    salaries: Vec<SalarieDsnDto>,
    payes: Vec<(asm::Salarie, paie::Bulletin)>,
    hors_bulletin: Vec<asm::Manque>,
}

async fn dossiers(
    conn: &mut PgConnection,
    etab: Uuid,
    employeur_id: Uuid,
    annee: i32,
    mois: i32,
) -> Result<Dossiers, EntDbError> {
    let (debut, fin) = crate::paie_rh12::bornes_mois(annee, mois as u32)?;
    let (employeur, parametres) = employeur_de(conn, etab, employeur_id).await?;
    let mut salaries = Vec::new();
    let mut payes = Vec::new();
    let mut vus = Vec::new();
    for (salarie, contrat, bulletin) in
        bulletins_valides(conn, etab, employeur_id, annee, mois).await?
    {
        let (a, dto) = salarie_de(conn, etab, salarie, Some(contrat)).await?;
        salaries.push(dto);
        payes.push((a, bulletin));
        vus.push(salarie);
    }
    // Sous contrat ce mois-là mais sans bulletin validé : jamais omis en silence.
    let absents: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT s.id FROM ent_rh_salarie s JOIN ent_rh_contrat c \
           ON c.etablissement_id = s.etablissement_id AND c.salarie_id = s.id \
          WHERE s.etablissement_id = $1 AND s.employeur_id = $2 AND c.etat IN ('signe', 'en_cours', 'rompu', 'termine') \
            AND c.du <= $4 AND COALESCE(LEAST(c.au, c.fin_le), c.au, c.fin_le, $4) >= $3 AND NOT (s.id = ANY($5))",
    )
    .bind(etab)
    .bind(employeur_id)
    .bind(debut)
    .bind(fin)
    .bind(&vus)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut hors_bulletin = Vec::new();
    for id in absents {
        let (_, dto) = salarie_de(conn, etab, id, None).await?;
        hors_bulletin.push(asm::Manque {
            qui: dto.nom.clone(),
            quoi: "sous contrat ce mois-là, sans bulletin validé".into(),
            ou: "Paie > Calculs".into(),
        });
        salaries.push(dto);
    }
    Ok(Dossiers {
        employeur,
        parametres,
        salaries,
        payes,
        hors_bulletin,
    })
}

/// Rang à prendre et déclaration remplacée : la suivante de la dernière déposée du même mois.
async fn rang_mensuel(
    conn: &mut PgConnection,
    etab: Uuid,
    employeur: Uuid,
    annee: i32,
    mois: i32,
    environnement: &str,
) -> Result<(i32, Option<Uuid>), EntDbError> {
    let x: Option<(i32, Uuid)> = sqlx::query_as(
        "SELECT rang, id FROM ent_dsn_declaration WHERE etablissement_id = $1 AND employeur_id = $2 AND annee = $3 \
         AND mois = $4 AND nature = 'mensuelle' AND environnement = $5 AND etat IN ('deposee', 'acceptee') \
         ORDER BY rang DESC LIMIT 1",
    )
    .bind(etab)
    .bind(employeur)
    .bind(annee)
    .bind(mois)
    .bind(environnement)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(x.map_or((0, None), |(r, id)| (r + 1, Some(id))))
}

fn borne(v: &str, max: usize) -> bool {
    v.chars().count() <= max && !v.chars().any(char::is_control)
}

impl PgEnt {
    /// Saisies, salariés du mois et liste de ce qui manque (`paie.dsn.generer`).
    pub async fn dsn_preparer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        employeur_id: Uuid,
        annee: i32,
        mois: i32,
    ) -> Result<PreparationDsnDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieDsnGenerer)
            .await?;
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let x = dossiers(&mut tx, etab, employeur_id, annee, mois).await?;
        tx.commit().await.map_err(db)?;
        let c = cadrage(annee, mois as u32, false, 0, jour)?;
        let mut manques = x.hors_bulletin;
        if let Err(m) = asm::assembler_mensuelle(&x.employeur, &c, &x.payes) {
            manques.extend(m);
        }
        Ok(PreparationDsnDto {
            parametres: x.parametres,
            salaries: x.salaries,
            manques: manques_dto(manques),
        })
    }

    /// Enregistre les saisies de l'employeur ; la liste des codes remplace la précédente.
    pub async fn dsn_parametrer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        p: &ParametresDsnDto,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieDsnGenerer)
            .await?;
        let champs: [(&str, usize); 18] = [
            (&p.emetteur_siret, 14),
            (&p.emetteur_raison_sociale, 80),
            (&p.voie, 120),
            (&p.code_postal, 5),
            (&p.localite, 80),
            (&p.contact_civilite, 2),
            (&p.contact_nom, 80),
            (&p.contact_courriel, 100),
            (&p.siege_nic, 5),
            (&p.code_apen, 6),
            (&p.champ_declaration, 2),
            (&p.pas_type_taux, 2),
            (&p.regime_maladie, 3),
            (&p.regime_vieillesse, 3),
            (&p.urssaf, 14),
            (&p.retraite, 14),
            (&p.prevoyance, 14),
            (&p.mutuelle, 14),
        ];
        if champs.iter().any(|(v, max)| !borne(v.trim(), *max)) {
            return Err(refus("une valeur dépasse la longueur admise par la DSN"));
        }
        for c in &p.codes {
            if c.code.len() != 3
                || !c.code.bytes().all(|b| b.is_ascii_digit())
                || ent_dsn::codes::Famille::lire(&c.famille).is_none()
                || ent_paie::catalogue::libelle(&c.rubrique).is_none()
            {
                return Err(refus(
                    "code de cotisation : rubrique connue, code à 3 chiffres et destinataire",
                ));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        employeur_de(&mut tx, etab, p.employeur_id).await?;
        let mut q = sqlx::query(
            "INSERT INTO ent_dsn_employeur (etablissement_id, employeur_id, emetteur_siret, emetteur_raison_sociale, voie, \
             code_postal, localite, contact_civilite, contact_nom, contact_courriel, siege_nic, code_apen, champ_declaration, \
             pas_type_taux, regime_maladie, regime_vieillesse, urssaf, retraite, prevoyance, mutuelle, modifie_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21) \
             ON CONFLICT (etablissement_id, employeur_id) DO UPDATE SET emetteur_siret = $3, emetteur_raison_sociale = $4, \
             voie = $5, code_postal = $6, localite = $7, contact_civilite = $8, contact_nom = $9, contact_courriel = $10, \
             siege_nic = $11, code_apen = $12, champ_declaration = $13, pas_type_taux = $14, regime_maladie = $15, \
             regime_vieillesse = $16, urssaf = $17, retraite = $18, prevoyance = $19, mutuelle = $20, \
             modifie_par_user_id = $21, modifie_le = now()",
        )
        .bind(etab)
        .bind(p.employeur_id);
        for (v, _) in champs {
            q = q.bind(v.trim().to_string());
        }
        q.bind(actor).execute(&mut *tx).await.map_err(db)?;
        sqlx::query("DELETE FROM ent_dsn_code WHERE etablissement_id = $1 AND employeur_id = $2")
            .bind(etab)
            .bind(p.employeur_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for c in &p.codes {
            sqlx::query(
                "INSERT INTO ent_dsn_code (etablissement_id, employeur_id, rubrique, code, famille) VALUES ($1,$2,$3,$4,$5) \
                 ON CONFLICT (etablissement_id, employeur_id, rubrique) DO UPDATE SET code = $4, famille = $5",
            )
            .bind(etab)
            .bind(p.employeur_id)
            .bind(&c.rubrique)
            .bind(&c.code)
            .bind(&c.famille)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Enregistre les données DSN d'un salarié.
    pub async fn dsn_salarie_saisir_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &SalarieDsnDto,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieDsnGenerer)
            .await?;
        let champs: [(&str, usize); 10] = [
            (&s.lieu_naissance, 30),
            (&s.voie, 120),
            (&s.code_postal, 5),
            (&s.localite, 80),
            (&s.nature_contrat, 2),
            (&s.statut_conventionnel, 2),
            (&s.statut_retraite, 2),
            (&s.pcs, 6),
            (&s.libelle_emploi, 120),
            (&s.sexe, 2),
        ];
        if champs.iter().any(|(v, max)| !borne(v.trim(), *max))
            || !["", "01", "02"].contains(&s.sexe.trim())
        {
            return Err(refus("une valeur dépasse ce que la DSN admet"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut q = sqlx::query(
            "INSERT INTO ent_dsn_salarie (etablissement_id, salarie_id, date_naissance, modifie_par_user_id, lieu_naissance, \
             voie, code_postal, localite, nature_contrat, statut_conventionnel, statut_retraite, pcs, libelle_emploi, sexe) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14) \
             ON CONFLICT (etablissement_id, salarie_id) DO UPDATE SET date_naissance = $3, modifie_par_user_id = $4, \
             lieu_naissance = $5, voie = $6, code_postal = $7, localite = $8, nature_contrat = $9, statut_conventionnel = $10, \
             statut_retraite = $11, pcs = $12, libelle_emploi = $13, sexe = $14, modifie_le = now()",
        )
        .bind(etab)
        .bind(s.salarie_id)
        .bind(s.date_naissance)
        .bind(actor);
        for (v, _) in champs {
            q = q.bind(v.trim().to_string());
        }
        q.execute(&mut *tx).await.map_err(|e| match e {
            sqlx::Error::Database(ref x) if x.code().as_deref() == Some("23503") => introuvable(),
            e => db(e),
        })?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Produit, contrôle et conserve la DSN mensuelle. Après un dépôt, c'est un « annule et remplace ».
    pub async fn dsn_generer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &GenererDsnBody,
        maintenant: DateTime<Utc>,
    ) -> Result<GenerationDsnDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieDsnGenerer)
            .await?;
        let environnement = if s.reel { "production" } else { "test_editeur" };
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let x = dossiers(&mut tx, etab, s.employeur_id, s.annee, s.mois).await?;
        let (rang, remplace) = rang_mensuel(
            &mut tx,
            etab,
            s.employeur_id,
            s.annee,
            s.mois,
            environnement,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        let c = cadrage(s.annee, s.mois as u32, s.reel, rang, jour)?;
        let mut manques = x.hors_bulletin;
        let declaration = match asm::assembler_mensuelle(&x.employeur, &c, &x.payes) {
            Ok(d) if manques.is_empty() => d,
            r => {
                manques.extend(r.err().unwrap_or_default());
                return Ok(GenerationDsnDto {
                    dsn: None,
                    manques: manques_dto(manques),
                    anomalies: Vec::new(),
                });
            }
        };
        let fichier = ent_dsn::generer(&declaration);
        let corps = EnregistrerDsnBody {
            annee: s.annee,
            mois: s.mois,
            nature: "mensuelle".into(),
            employeur_id: Some(s.employeur_id),
            salarie_id: None,
            type_declaration: if rang == 0 {
                "normale"
            } else {
                "annule_remplace"
            }
            .into(),
            norme: c.norme.code().into(),
            rang,
            annule_remplace_id: remplace,
            objet_id: None,
            empreinte: fichier.empreinte.clone(),
            environnement: environnement.into(),
            anomalies: Vec::new(),
        };
        self.dsn_conserver(etab, actor, role, corps, fichier, None, maintenant)
            .await
    }

    /// Produit un signalement d'arrêt, de reprise ou de fin de contrat.
    pub async fn dsn_signaler_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &SignalementDsnBody,
        maintenant: DateTime<Utc>,
    ) -> Result<GenerationDsnDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieDsnGenerer)
            .await?;
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let employeur_id: Uuid = sqlx::query_scalar(
            "SELECT employeur_id FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(s.salarie_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let (employeur, _) = employeur_de(&mut tx, etab, employeur_id).await?;
        let (salarie, _) = salarie_de(&mut tx, etab, s.salarie_id, None).await?;
        // Dernier arrêt enregistré et non annulé.
        let arret: Option<(NaiveDate, NaiveDate, bool, DateTime<Utc>)> = sqlx::query_as(
            "SELECT du, au, professionnel, declare_le FROM ent_paie_arret WHERE etablissement_id = $1 AND salarie_id = $2 \
             AND annule_le IS NULL ORDER BY du DESC LIMIT 1",
        )
        .bind(etab)
        .bind(s.salarie_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let manque = |quoi: &str| GenerationDsnDto {
            dsn: None,
            manques: vec![ManqueDsnDto {
                qui: salarie.qui.clone(),
                quoi: quoi.into(),
                ou: "le formulaire du signalement, ou le dossier du salarié".into(),
            }],
            anomalies: Vec::new(),
        };
        let motif_arret = if s.motif.trim().is_empty() && arret.is_some_and(|a| !a.2) {
            "01".to_string()
        } else {
            s.motif.trim().to_string()
        };
        let dernier = s
            .dernier_jour_travaille
            .or_else(|| arret.and_then(|a| a.0.pred_opt()));
        let mut connaissance = s.connaissance;
        let (evenement, fait) = match s.nature.as_str() {
            "arret" => {
                let Some(dj) = dernier else {
                    return Ok(manque("dernier jour travaillé"));
                };
                connaissance = connaissance.or_else(|| arret.map(|a| a.3.date_naive()));
                let fin = s.date_evenement.or_else(|| arret.map(|a| a.1));
                (
                    Evenement::Arret {
                        motif: motif_arret,
                        dernier_jour_travaille: d(dj)?,
                        fin_previsionnelle: fin.map(d).transpose()?,
                        subrogation: s.subrogation,
                    },
                    dj,
                )
            }
            "reprise" => {
                let reprise = s
                    .date_evenement
                    .or_else(|| arret.and_then(|a| a.1.succ_opt()));
                let (Some(dj), Some(r)) = (dernier, reprise) else {
                    return Ok(manque("dernier jour travaillé et date de reprise"));
                };
                (
                    Evenement::Reprise {
                        motif: motif_arret,
                        motif_reprise: if s.motif_reprise.trim().is_empty() {
                            "01".into()
                        } else {
                            s.motif_reprise.trim().into()
                        },
                        dernier_jour_travaille: d(dj)?,
                        date_reprise: d(r)?,
                        subrogation: s.subrogation,
                    },
                    r,
                )
            }
            "fin_contrat" => {
                let fin = match s.date_evenement {
                    Some(f) => Some(f),
                    None => salarie.contrat_fin.and_then(|f| {
                        NaiveDate::from_ymd_opt(f.annee, f.mois.into(), f.jour.into())
                    }),
                };
                let Some(f) = fin else {
                    return Ok(manque("date de fin du contrat"));
                };
                (
                    Evenement::FinContrat {
                        date_fin: d(f)?,
                        motif_rupture: s.motif.trim().into(),
                        dernier_jour_paye: s.dernier_jour_paye.map(d).transpose()?,
                    },
                    f,
                )
            }
            _ => return Err(refus("signalement : arret, reprise ou fin_contrat")),
        };
        let connaissance = connaissance.unwrap_or(jour);
        let c = cadrage(fait.year(), fait.month(), s.reel, 0, jour)?;
        let signalement =
            match asm::assembler_signalement(&employeur, &c, &salarie, evenement, d(connaissance)?)
            {
                Ok(x) => x,
                Err(m) => {
                    return Ok(GenerationDsnDto {
                        dsn: None,
                        manques: manques_dto(m),
                        anomalies: Vec::new(),
                    })
                }
            };
        let fichier = ent_dsn::generer_signalement(&signalement, d(jour)?);
        let corps = EnregistrerDsnBody {
            annee: fait.year(),
            mois: fait.month() as i32,
            nature: s.nature.clone(),
            employeur_id: Some(employeur_id),
            salarie_id: Some(s.salarie_id),
            type_declaration: "normale".into(),
            norme: c.norme.code().into(),
            rang: 0,
            annule_remplace_id: None,
            objet_id: None,
            empreinte: fichier.empreinte.clone(),
            environnement: if s.reel { "production" } else { "test_editeur" }.into(),
            anomalies: Vec::new(),
        };
        self.dsn_conserver(etab, actor, role, corps, fichier, Some(fait), maintenant)
            .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn dsn_conserver(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        mut corps: EnregistrerDsnBody,
        fichier: ent_dsn::Fichier,
        fait_le: Option<NaiveDate>,
        maintenant: DateTime<Utc>,
    ) -> Result<GenerationDsnDto, EntDbError> {
        let anomalies: Vec<AnomalieLueDsnDto> = fichier
            .anomalies
            .iter()
            .map(|a| AnomalieLueDsnDto {
                code: a.code.to_string(),
                gravite: match a.gravite {
                    ent_dsn::Gravite::Bloquante => "bloquante",
                    ent_dsn::Gravite::NonBloquante => "non_bloquante",
                }
                .into(),
                rubrique: a.rubrique.chars().take(20).collect(),
                message: a.message.chars().take(500).collect(),
            })
            .collect();
        corps.anomalies = anomalies
            .iter()
            .map(|a| AnomalieDsnBody {
                code: a.code.clone(),
                gravite: a.gravite.clone(),
                rubrique: a.rubrique.clone(),
            })
            .collect();
        let piece = PieceDsn {
            fait_le,
            texte: &fichier.texte,
            messages: anomalies.iter().map(|a| a.message.clone()).collect(),
        };
        let dsn = self
            .dsn_enregistrer_piece(etab, actor, role, &corps, Some(piece), maintenant)
            .await?;
        Ok(GenerationDsnDto {
            dsn: Some(dsn),
            manques: Vec::new(),
            anomalies,
        })
    }

    /// Anomalies d'une déclaration (`paie.dsn.generer` ou `paie.dsn.deposer`).
    pub async fn dsn_anomalies_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<AnomalieLueDsnDto>, EntDbError> {
        self.dsn_lire_ou_deposer(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(String, String, String, Option<String>)> = sqlx::query_as(
            "SELECT code, gravite, rubrique, message FROM ent_dsn_anomalie WHERE etablissement_id = $1 AND declaration_id = $2 \
             ORDER BY gravite, code, rubrique",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(code, gravite, rubrique, m)| AnomalieLueDsnDto {
                code,
                gravite,
                rubrique,
                message: m.unwrap_or_default(),
            })
            .collect())
    }

    /// Octets du fichier conservé (ISO-8859-1) et son nom. Chaque téléchargement est journalisé.
    pub async fn dsn_fichier_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(String, Vec<u8>), EntDbError> {
        self.dsn_lire_ou_deposer(etab, actor, role).await?;
        // R-RH58 : le fichier porte le NIR, le taux et l'impôt de chacun : réservé à qui établit la paie.
        if !self.paie_voit_impot(etab, actor, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (scelle, annee, mois, nature): (String, i32, i32, String) = sqlx::query_as(
            "SELECT f.contenu_chiffre, x.annee, x.mois, x.nature FROM ent_dsn_fichier f JOIN ent_dsn_declaration x \
               ON x.etablissement_id = f.etablissement_id AND x.id = f.declaration_id \
             WHERE f.etablissement_id = $1 AND f.declaration_id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let texte = ChampsSensibles::depuis_env()
            .ouvrir(T_FICHIER, "contenu_chiffre", id, &scelle)
            .map_err(EntDbError::Domain)?;
        sqlx::query(
            "INSERT INTO ent_dsn_telechargement (id, etablissement_id, declaration_id, acteur_user_id) VALUES ($1,$2,$3,$4)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let octets = texte
            .chars()
            .map(|c| u8::try_from(c).unwrap_or(b'?'))
            .collect();
        Ok((format!("dsn-{annee}-{mois:02}-{nature}.dsn"), octets))
    }
}
