//! **Versement aux archives** (socle 27, L26 ; RGP-276 à RGP-282, §8.5) : un paquet ZIP au format d'échange des archives
//! publiques (SEDA 2.2 : `manifest.xml` et `content/`), un bordereau, la transmission et l'accusé de réception.
//!
//! ScolIA **prépare** les versements ; il n'est pas un système d'archivage électronique (R-RG23). L'élimination locale n'est
//! possible qu'après l'accusé de réception. Le manifeste a été contrôlé sur le schéma SEDA 2.2 publié avec les outils Vitam ; le
//! service d'archives peut demander d'autres métadonnées (accord de versement, règles de gestion).

use crate::conservation_ecrans::{meta, tableau_pdf, FichierRecu};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_object::ObjectStore;
use ent_pdf::{Align, Colonne, Document, Ligne, Tableau};
use ent_types::conservation::*;
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, Row};
use std::fmt::Write as _;
use uuid::Uuid;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

/// Le paquet se prépare en mémoire : au-delà, un critère plus sélectif s'impose.
const TAILLE_MAX_PAQUET: usize = 300 * 1024 * 1024;

/// Un fichier du paquet et sa place dans le plan de classement.
struct Piece {
    /// Dossier auquel la pièce appartient (rang dans `Paquet::dossiers`).
    dossier: usize,
    titre: String,
    nom: String,
    mime: &'static str,
    octets: Vec<u8>,
}

struct Dossier {
    titre: String,
    du: Option<NaiveDate>,
    au: Option<NaiveDate>,
}

struct Paquet {
    id: Uuid,
    titre: String,
    description: String,
    uai: String,
    service: String,
    dossiers: Vec<Dossier>,
    pieces: Vec<Piece>,
}

fn x(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .fold(String::with_capacity(s.len()), |mut o, c| {
            match c {
                '&' => o.push_str("&amp;"),
                '<' => o.push_str("&lt;"),
                '>' => o.push_str("&gt;"),
                '"' => o.push_str("&quot;"),
                c => o.push(c),
            }
            o
        })
}

fn hexa(octets: &[u8]) -> String {
    Sha256::digest(octets)
        .iter()
        .fold(String::with_capacity(64), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// Bordereau SEDA 2.2 (`ArchiveTransfer`). Fonction pure et déterministe.
fn manifeste(p: &Paquet, maintenant: DateTime<Utc>) -> String {
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ArchiveTransfer xmlns=\"fr:gouv:culture:archivesdefrance:seda:v2.2\">\n");
    let _ = write!(
        s,
        "  <Comment>{}</Comment>\n  <Date>{}</Date>\n  <MessageIdentifier>scolia-{}</MessageIdentifier>\n  <CodeListVersions>\n    \
         <MessageDigestAlgorithmCodeListVersion>MessageDigestAlgorithmCodeListVersion0</MessageDigestAlgorithmCodeListVersion>\n    \
         <FileFormatCodeListVersion>FileFormatCodeListVersion0</FileFormatCodeListVersion>\n  </CodeListVersions>\n  <DataObjectPackage>\n",
        x(&p.titre),
        maintenant.to_rfc3339_opts(SecondsFormat::Secs, true),
        p.id
    );
    for (i, f) in p.pieces.iter().enumerate() {
        let _ = write!(
            s,
            "    <DataObjectGroup id=\"GOT{i}\">\n      <BinaryDataObject id=\"BDO{i}\">\n        <DataObjectVersion>BinaryMaster_1</DataObjectVersion>\n        \
             <Uri>content/{}</Uri>\n        <MessageDigest algorithm=\"SHA-256\">{}</MessageDigest>\n        <Size>{}</Size>\n        \
             <FormatIdentification><MimeType>{}</MimeType></FormatIdentification>\n        <FileInfo><Filename>{}</Filename></FileInfo>\n      \
             </BinaryDataObject>\n    </DataObjectGroup>\n",
            x(&f.nom),
            hexa(&f.octets),
            f.octets.len(),
            f.mime,
            x(&f.nom)
        );
    }
    let dates = |du: Option<NaiveDate>, au: Option<NaiveDate>| {
        let mut d = String::new();
        if let Some(v) = du {
            let _ = write!(d, "<StartDate>{v}</StartDate>");
        }
        if let Some(v) = au {
            let _ = write!(d, "<EndDate>{v}</EndDate>");
        }
        d
    };
    let _ = write!(
        s,
        "    <DescriptiveMetadata>\n      <ArchiveUnit id=\"AU\">\n        <Content><DescriptionLevel>RecordGrp</DescriptionLevel><Title>{}</Title>\
         <Description>{}</Description>{}</Content>\n",
        x(&p.titre),
        x(&p.description),
        dates(p.dossiers.iter().filter_map(|d| d.du).min(), p.dossiers.iter().filter_map(|d| d.au).max())
    );
    for (i, d) in p.dossiers.iter().enumerate() {
        let _ = write!(
            s,
            "        <ArchiveUnit id=\"AU{i}\">\n          <Content><DescriptionLevel>File</DescriptionLevel><Title>{}</Title>{}</Content>\n",
            x(&d.titre),
            dates(d.du, d.au)
        );
        for (j, f) in p.pieces.iter().enumerate().filter(|(_, f)| f.dossier == i) {
            let _ = writeln!(
                s,
                "          <ArchiveUnit id=\"AU{i}P{j}\"><Content><DescriptionLevel>Item</DescriptionLevel><Title>{}</Title></Content>\
                 <DataObjectReference><DataObjectGroupReferenceId>GOT{j}</DataObjectGroupReferenceId></DataObjectReference></ArchiveUnit>",
                x(&f.titre)
            );
        }
        s.push_str("        </ArchiveUnit>\n");
    }
    let _ = write!(
        s,
        "      </ArchiveUnit>\n    </DescriptiveMetadata>\n    <ManagementMetadata>\n      <OriginatingAgencyIdentifier>{0}</OriginatingAgencyIdentifier>\n      \
         <SubmissionAgencyIdentifier>{0}</SubmissionAgencyIdentifier>\n    </ManagementMetadata>\n  </DataObjectPackage>\n  \
         <ArchivalAgency><Identifier>{1}</Identifier></ArchivalAgency>\n  <TransferringAgency><Identifier>{0}</Identifier></TransferringAgency>\n</ArchiveTransfer>\n",
        x(&p.uai),
        x(&p.service)
    );
    s
}

fn jma(d: Option<NaiveDate>) -> String {
    d.map_or_else(|| "non connue".into(), |d| d.format("%d/%m/%Y").to_string())
}

/// Une valeur de tableur ne doit jamais devenir une formule.
fn cellule(v: &str) -> String {
    let v = if v.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{v}")
    } else {
        v.to_string()
    };
    format!("\"{}\"", v.replace('"', "\"\""))
}

/// Tableau à deux colonnes, lisible par un tableur français.
pub fn csv_deux_colonnes(lignes: &[(String, String)]) -> String {
    let mut s = String::from("\u{feff}Rubrique;Valeur\r\n");
    for (k, v) in lignes {
        let _ = write!(s, "{};{}\r\n", cellule(k), cellule(v));
    }
    s
}

const COL: &str = "v.id, v.libelle, v.service, v.etat, v.objets, v.cree_le, v.transmis_le, v.accuse_reference, v.accuse_le, \
                   v.paquet_sha256, v.taille_octets";

fn versement_de(r: &sqlx::postgres::PgRow) -> Result<VersementDto, EntDbError> {
    Ok(VersementDto {
        id: r.try_get("id").map_err(db)?,
        libelle: r.try_get("libelle").map_err(db)?,
        service: r.try_get("service").map_err(db)?,
        etat: r.try_get("etat").map_err(db)?,
        objets: i64::from(r.try_get::<i32, _>("objets").map_err(db)?),
        cree_le: r.try_get("cree_le").map_err(db)?,
        transmis_le: r.try_get("transmis_le").map_err(db)?,
        accuse_reference: r.try_get("accuse_reference").map_err(db)?,
        accuse_le: r.try_get("accuse_le").map_err(db)?,
        empreinte: r.try_get("paquet_sha256").map_err(db)?,
        taille_octets: r.try_get("taille_octets").map_err(db)?,
    })
}

async fn lire(
    c: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<VersementDto, EntDbError> {
    let r = sqlx::query(&format!(
        "SELECT {COL} FROM arc_versement v WHERE v.etablissement_id = $1 AND v.id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or(EntDbError::Domain(DomainError::NotFound))?;
    versement_de(&r)
}

/// Le paquet nominatif quitte le stockage (repris par la tâche de fond en cas d'échec).
async fn retirer_paquet(c: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO cons_fichier_a_retirer (id, etablissement_id, cle_objet)
         SELECT gen_random_uuid(), $1, paquet_cle_objet FROM arc_versement WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}

impl PgEnt {
    /// Versements et années dont la liste des élèves peut partir (droit `conformite.lire`).
    pub async fn archives_page(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ArchivesDto, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConformiteLire)
            .await?;
        let peut_verser = self
            .a_action_etablissement(etab, acteur, role, Action::ConservationVisaSaisir)
            .await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let versements = sqlx::query(&format!(
            "SELECT {COL} FROM arc_versement v WHERE v.etablissement_id = $1 ORDER BY v.cree_le DESC, v.id LIMIT 200"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(versement_de)
        .collect::<Result<_, _>>()?;
        let registres = sqlx::query_as::<_, (Uuid, String, i64, bool)>(
            "SELECT a.id, a.libelle,
                    (SELECT count(DISTINCT i.eleve_id) FROM ent_eleve_inscription i WHERE i.etablissement_id = $1 AND i.annee_id = a.id),
                    EXISTS (SELECT 1 FROM arc_versement v WHERE v.etablissement_id = $1 AND v.annee_id = a.id AND v.etat <> 'annule')
               FROM ent_annee_scolaire a
              WHERE a.etablissement_id = $1 AND a.date_fin < $2 AND NOT a.courante ORDER BY a.date_debut DESC",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .map(|(annee_id, libelle, eleves, verse)| RegistreAnnuelDto { annee_id, libelle, eleves, verse })
        .collect();
        tx.commit().await?;
        Ok(ArchivesDto {
            versements,
            registres,
            peut_verser,
        })
    }

    /// RGP-276, RGP-277 — prépare un versement : les dossiers mis à part dans une relecture validée, ou la liste des élèves d'une
    /// année close. Droit `conservation.visa.saisir`. Tracé (R-RG8) : le paquet contient des dossiers nominatifs.
    pub async fn archives_preparer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        b: &PreparerVersementReq,
    ) -> Result<VersementDto, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationVisaSaisir)
            .await?;
        let service = b.service.trim();
        if !(2..=200).contains(&service.chars().count()) {
            return Err(EntDbError::SaisieInvalide(
                "indiquez le service d'archives (2 à 200 caractères)",
            ));
        }
        self.tracer_acces_sensible(
            etab,
            acteur,
            role,
            None,
            "conservation",
            "versement_prepare",
            "Préparation d'un versement aux archives",
        )
        .await?;
        self.tracer_paquet(
            etab,
            acteur,
            role,
            (b.lot_id, b.annee_id),
            "versement_prepare",
            "Dossier mis dans un versement aux archives",
        )
        .await?;
        let id = Uuid::new_v4();
        let (paquet, objets) = match (b.lot_id, b.annee_id) {
            (Some(lot), None) => self.paquet_dossiers(etab, id, lot, service).await?,
            (None, Some(annee)) => self.paquet_registre(etab, id, annee, service).await?,
            _ => {
                return Err(EntDbError::SaisieInvalide(
                    "choisissez une relecture ou une année",
                ))
            }
        };
        let nb = objets.len();
        let titre = paquet.titre.clone();
        let zip = tokio::task::spawn_blocking(move || {
            let m = manifeste(&paquet, Utc::now());
            let mut entrees = vec![("manifest.xml".to_string(), m.into_bytes())];
            entrees.extend(
                paquet
                    .pieces
                    .into_iter()
                    .map(|p| (format!("content/{}", p.nom), p.octets)),
            );
            ent_object::zip::ecrire(&entrees)
        })
        .await
        .ok()
        .flatten()
        .ok_or(EntDbError::ConflitDossier(
            "le paquet dépasse la taille possible : choisissez moins de dossiers",
        ))?;
        let cle = ObjectStore::key_for(etab, "archives_versement", id, "zip");
        let info = self.objet_put(&cle, &zip).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some("application/zip")).await?;
        let ecrit = sqlx::query(
            "INSERT INTO arc_versement (id, etablissement_id, lot_id, annee_id, libelle, service, objets, paquet_cle_objet, paquet_sha256,
                                        taille_octets, cree_par_compte_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(id)
        .bind(etab)
        .bind(b.lot_id)
        .bind(b.annee_id)
        .bind(&titre)
        .bind(service)
        .bind(i32::try_from(nb).unwrap_or(i32::MAX))
        .bind(&cle)
        .bind(&info.sha256)
        .bind(i64::try_from(zip.len()).unwrap_or(i64::MAX))
        .bind(acteur)
        .execute(&mut *tx)
        .await;
        if let Err(e) = ecrit {
            let _ = tx.rollback().await;
            let _ = self.objet_supprimer(&cle).await;
            return Err(match e {
                sqlx::Error::Database(ref d) if d.is_unique_violation() => {
                    EntDbError::ConflitDossier("un versement existe déjà pour ce choix")
                }
                autre => db(autre),
            });
        }
        for (t, o) in &objets {
            sqlx::query("INSERT INTO arc_versement_objet (id, etablissement_id, versement_id, objet_type, objet_id) VALUES ($1, $2, $3, $4, $5)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(t)
                .bind(o)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        let v = lire(&mut tx, etab, id, false).await?;
        tx.commit().await?;
        Ok(v)
    }

    /// R-RG8 — avant de constituer ou de servir un paquet : aucun élève que cet acteur ne pourrait pas ouvrir, et une trace au nom
    /// de chacun. Le refus ne dit pas qui.
    async fn tracer_paquet(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        (lot, annee): (Option<Uuid>, Option<Uuid>),
        action: &str,
        libelle: &str,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let eleves: Vec<Uuid> = sqlx::query_scalar(
            "SELECT objet_id FROM cons_lot_objet
              WHERE etablissement_id = $1 AND lot_id = $2 AND objet_type = 'eleve' AND a_verser AND retire_le IS NULL
             UNION SELECT eleve_id FROM ent_eleve_inscription WHERE etablissement_id = $1 AND annee_id = $3",
        )
        .bind(etab)
        .bind(lot)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if !self
            .eleves_caches_a(&mut tx, etab, acteur, role, &eleves)
            .await?
            .is_empty()
        {
            return Err(EntDbError::ConflitDossier(
                "ce paquet contient un dossier que votre rôle n'ouvre pas : demandez à la direction de s'en charger",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_journal_modif (id, etablissement_id, eleve_id, domaine, action, libelle, payload, visible_famille, actor_user_id)
             SELECT gen_random_uuid(), $1, e, 'consultation', $3, $4, jsonb_build_object('role', $5::text), false, $6 FROM unnest($2::uuid[]) e",
        )
        .bind(etab)
        .bind(&eleves)
        .bind(action)
        .bind(libelle)
        .bind(role)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(())
    }

    async fn emetteur(
        &self,
        c: &mut PgConnection,
        etab: Uuid,
    ) -> Result<(String, String), EntDbError> {
        let nom = crate::violations::nom_etablissement(c, etab).await?;
        let uai: Option<String> = sqlx::query_scalar(
            "SELECT uai FROM ent_etablissement_profil WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .flatten();
        let uai = uai
            .filter(|u| !u.trim().is_empty())
            .unwrap_or_else(|| nom.clone());
        Ok((nom, uai))
    }

    async fn paquet_dossiers(
        &self,
        etab: Uuid,
        id: Uuid,
        lot: Uuid,
        service: &str,
    ) -> Result<(Paquet, Vec<(String, Uuid)>), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let etat: String =
            sqlx::query_scalar("SELECT etat FROM cons_lot WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(lot)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        if !matches!(etat.as_str(), "a_viser" | "valide" | "vise") {
            return Err(EntDbError::ConflitDossier(
                "la relecture doit d'abord être validée : le choix des dossiers est alors fixé",
            ));
        }
        let eleves: Vec<(Uuid, String, Option<String>, Option<NaiveDate>, Option<String>)> = sqlx::query_as(
            "SELECT e.id, e.nom || ' ' || e.prenom, array_to_string(e.prenoms, ' '), e.date_naissance, e.numero
               FROM cons_lot_objet o JOIN ent_eleve e ON e.etablissement_id = o.etablissement_id AND e.id = o.objet_id
              WHERE o.etablissement_id = $1 AND o.lot_id = $2 AND o.objet_type = 'eleve' AND o.retire_le IS NULL AND o.a_verser
              ORDER BY e.nom, e.prenom, e.id",
        )
        .bind(etab)
        .bind(lot)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if eleves.is_empty() {
            return Err(EntDbError::ConflitDossier(
                "aucun dossier n'est mis à part pour les archives",
            ));
        }
        let (etablissement, uai) = self.emetteur(&mut tx, etab).await?;
        let (mut dossiers, mut pieces, mut total) = (Vec::new(), Vec::new(), 0_usize);
        for (i, (eleve, nom, prenoms, naissance, numero)) in eleves.iter().enumerate() {
            let passages: Vec<(NaiveDate, Option<NaiveDate>, Option<String>)> = sqlx::query_as(
                "SELECT date_entree, date_sortie, CASE WHEN NOT public.ent_eleve_confidentiel($1, $2) THEN destination_libelle END
                   FROM ent_eleve_scolarisation
                  WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY date_entree",
            )
            .bind(etab)
            .bind(eleve)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let annees: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(
                "SELECT annee_scolaire, niveau, classe FROM ent_eleve_scolarite_annee
                  WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY annee_scolaire",
            )
            .bind(etab)
            .bind(eleve)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let mut lignes = vec![
                ("Établissement".to_string(), etablissement.clone()),
                ("Élève".into(), nom.clone()),
                ("Prénoms".into(), prenoms.clone().unwrap_or_default()),
                ("Naissance".into(), jma(*naissance)),
                ("Numéro".into(), numero.clone().unwrap_or_default()),
            ];
            for (e, s, vers) in &passages {
                lignes.push((
                    "Présence dans l'établissement".into(),
                    format!(
                        "du {} au {}{}",
                        jma(Some(*e)),
                        jma(*s),
                        vers.as_ref()
                            .map(|v| format!(", parti vers {v}"))
                            .unwrap_or_default()
                    ),
                ));
            }
            for (a, niveau, classe) in &annees {
                lignes.push((
                    format!("Année {a}"),
                    [niveau.as_deref(), classe.as_deref()]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(", "),
                ));
            }
            let mut d = Document::new(meta("Fiche de scolarité"))
                .avec_pied("Fiche établie pour le versement aux archives.");
            d.titre("Fiche de scolarité");
            tableau_pdf(&mut d, &lignes);
            let octets = d.octets();
            total += octets.len();
            pieces.push(Piece {
                dossier: i,
                titre: "Fiche de scolarité".into(),
                nom: format!("d{i:05}-fiche.pdf"),
                mime: "application/pdf",
                octets,
            });
            // Dernière version publiée de chaque bulletin.
            let bulletins: Vec<(String, String)> = sqlx::query_as(
                "SELECT DISTINCT ON (b.periode_id) COALESCE(p.libelle, 'période'), b.storage_key FROM ent_bulletin b
                   LEFT JOIN ent_note_periode p ON p.etablissement_id = b.etablissement_id AND p.id = b.periode_id
                  WHERE b.etablissement_id = $1 AND b.eleve_id = $2 AND b.publie_le IS NOT NULL AND b.storage_key NOT LIKE 'efface/%'
                  ORDER BY b.periode_id, b.version DESC",
            )
            .bind(etab)
            .bind(eleve)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for (n, (periode, cle)) in bulletins.into_iter().enumerate() {
                crate::objets::exiger_cle_de(etab, &cle)?;
                let octets = self.objet_get(&cle).await?;
                total += octets.len();
                if total > TAILLE_MAX_PAQUET {
                    return Err(EntDbError::ConflitDossier(
                        "le paquet dépasse 300 Mo : choisissez moins de dossiers",
                    ));
                }
                pieces.push(Piece {
                    dossier: i,
                    titre: format!("Bulletin, {periode}"),
                    nom: format!("d{i:05}-bulletin-{n:02}.pdf"),
                    mime: "application/pdf",
                    octets,
                });
            }
            dossiers.push(Dossier {
                titre: format!("Dossier de {nom}"),
                du: passages.first().map(|p| p.0),
                au: passages.last().and_then(|p| p.1),
            });
        }
        tx.commit().await?;
        let objets = eleves.iter().map(|e| ("eleve".to_string(), e.0)).collect();
        Ok((
            Paquet {
                id,
                titre: "Dossiers scolaires d'anciens élèves".into(),
                description: format!("{} dossier(s) scolaire(s) d'anciens élèves de {etablissement}, retenus au tri.", dossiers.len()),
                uai,
                service: service.into(),
                dossiers,
                pieces,
            },
            objets,
        ))
    }

    async fn paquet_registre(
        &self,
        etab: Uuid,
        id: Uuid,
        annee: Uuid,
        service: &str,
    ) -> Result<(Paquet, Vec<(String, Uuid)>), EntDbError> {
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (libelle, du, au): (String, NaiveDate, NaiveDate) = sqlx::query_as(
            "SELECT libelle, date_debut, date_fin FROM ent_annee_scolaire
              WHERE etablissement_id = $1 AND id = $2 AND date_fin < $3 AND NOT courante",
        )
        .bind(etab)
        .bind(annee)
        .bind(jour)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let lignes: Vec<(Option<String>, String, String, Option<NaiveDate>, Option<String>, Option<NaiveDate>, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT e.numero, e.nom, COALESCE(array_to_string(e.prenoms, ' '), e.prenom), e.date_naissance,
                    (SELECT s.classe FROM ent_eleve_scolarite_annee s
                      WHERE s.etablissement_id = $1 AND s.eleve_id = e.id AND s.annee_scolaire = $3 ORDER BY s.id LIMIT 1),
                    c.date_entree, c.date_sortie
               FROM (SELECT DISTINCT eleve_id, scolarisation_id FROM ent_eleve_inscription WHERE etablissement_id = $1 AND annee_id = $2) i
               JOIN ent_eleve e ON e.etablissement_id = $1 AND e.id = i.eleve_id
               LEFT JOIN ent_eleve_scolarisation c ON c.etablissement_id = $1 AND c.id = i.scolarisation_id
              ORDER BY e.nom, e.prenom, e.id",
        )
        .bind(etab)
        .bind(annee)
        .bind(&libelle)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if lignes.is_empty() {
            return Err(EntDbError::ConflitDossier(
                "aucun élève n'est inscrit sur cette année",
            ));
        }
        let (etablissement, uai) = self.emetteur(&mut tx, etab).await?;
        tx.commit().await?;
        let mut csv = String::from("\u{feff}Numéro;Nom;Prénoms;Naissance;Classe;Entrée;Sortie\r\n");
        let mut t = Tableau::new(vec![
            Colonne::new("Numéro", 1.2, Align::Gauche),
            Colonne::new("Nom", 2.2, Align::Gauche),
            Colonne::new("Prénoms", 2.4, Align::Gauche),
            Colonne::new("Naissance", 1.3, Align::Gauche),
            Colonne::new("Classe", 1.2, Align::Gauche),
            Colonne::new("Entrée", 1.3, Align::Gauche),
            Colonne::new("Sortie", 1.3, Align::Gauche),
        ]);
        let court = |d: Option<NaiveDate>| {
            d.map(|d| d.format("%d/%m/%Y").to_string())
                .unwrap_or_default()
        };
        for (numero, nom, prenoms, ne, classe, entree, sortie) in &lignes {
            let c = vec![
                numero.clone().unwrap_or_default(),
                nom.clone(),
                prenoms.clone(),
                court(*ne),
                classe.clone().unwrap_or_default(),
                court(*entree),
                court(*sortie),
            ];
            csv.push_str(&c.iter().map(|v| cellule(v)).collect::<Vec<_>>().join(";"));
            csv.push_str("\r\n");
            t.lignes.push(Ligne::new(c));
        }
        let titre = format!("Registre des élèves, {libelle}");
        let mut d = Document::new(meta(&titre))
            .avec_en_tete(&etablissement)
            .avec_pied("Registre établi pour le versement aux archives.");
        d.titre(&titre);
        d.paragraphe(&format!("{} élève(s) inscrit(s).", lignes.len()));
        d.tableau(&t);
        Ok((
            Paquet {
                id,
                titre: titre.clone(),
                description: format!(
                    "Liste des {} élève(s) inscrit(s) à {etablissement} sur l'année {libelle}.",
                    lignes.len()
                ),
                uai,
                service: service.into(),
                dossiers: vec![Dossier {
                    titre,
                    du: Some(du),
                    au: Some(au),
                }],
                pieces: vec![
                    Piece {
                        dossier: 0,
                        titre: "Registre (PDF)".into(),
                        nom: "registre.pdf".into(),
                        mime: "application/pdf",
                        octets: d.octets(),
                    },
                    Piece {
                        dossier: 0,
                        titre: "Registre (tableur)".into(),
                        nom: "registre.csv".into(),
                        mime: "text/csv",
                        octets: csv.into_bytes(),
                    },
                ],
            },
            vec![("annee_scolaire".into(), annee)],
        ))
    }

    /// Le paquet, empreinte vérifiée. Tracé avant d'être servi (R-RG8).
    pub async fn archives_paquet(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationVisaSaisir)
            .await?;
        self.tracer_acces_sensible(
            etab,
            acteur,
            role,
            None,
            "conservation",
            "versement_telecharge",
            "Téléchargement d'un versement aux archives",
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (cle, sha, etat, lot, annee): (String, String, String, Option<Uuid>, Option<Uuid>) = sqlx::query_as(
            "SELECT paquet_cle_objet, paquet_sha256, etat, lot_id, annee_id FROM arc_versement WHERE etablissement_id = $1 AND id = $2 AND etat <> 'annule'",
        )
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        tx.commit().await?;
        if etat == "accuse" {
            return Err(EntDbError::ConflitDossier(
                "le service d'archives a accusé réception : le paquet a été retiré d'ici, seul le bordereau reste",
            ));
        }
        if etat == "prepare" {
            let perime: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM arc_versement_objet o JOIN cons_lot_objet l ON l.etablissement_id = $1 AND l.lot_id = $3
                                   AND l.objet_type = o.objet_type AND l.objet_id = o.objet_id AND l.retire_le IS NOT NULL
                                 WHERE o.etablissement_id = $1 AND o.versement_id = $2)",
            )
            .bind(etab)
            .bind(id)
            .bind(lot)
            .fetch_one(&mut *TenantTx::begin(self.pool(), etab).await?)
            .await
            .map_err(db)?;
            if perime {
                return Err(EntDbError::ConflitDossier(
                    "un dossier de ce paquet n'est plus à verser (élève revenu ou durée allongée) : annulez ce versement et préparez-en un autre",
                ));
            }
        }
        self.tracer_paquet(
            etab,
            acteur,
            role,
            (lot, annee),
            "versement_telecharge",
            "Dossier téléchargé dans un versement aux archives",
        )
        .await?;
        crate::objets::exiger_cle_de(etab, &cle)?;
        let octets = self.objet_get(&cle).await?;
        if hexa(&octets) != sha {
            return Err(EntDbError::ConflitDossier(
                "le paquet ne correspond plus à son empreinte : préparez un nouveau versement",
            ));
        }
        Ok(octets)
    }

    /// Bordereau de versement (RGP-277).
    pub async fn archives_bordereau_pdf(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConformiteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let v = lire(&mut tx, etab, id, false).await?;
        let (nom, uai) = self.emetteur(&mut tx, etab).await?;
        let quand = crate::violations::instants_locaux(&mut tx, etab, &[v.cree_le]).await?;
        tx.commit().await?;
        let mut lignes = vec![
            (
                "Service versant".to_string(),
                if uai == nom {
                    nom
                } else {
                    format!("{nom} ({uai})")
                },
            ),
            ("Service d'archives".into(), v.service),
            ("Numéro du versement".into(), format!("scolia-{}", v.id)),
            ("Contenu".into(), v.libelle),
            ("Nombre de dossiers".into(), v.objets.to_string()),
            (
                "Préparé le".into(),
                quand
                    .get(&v.cree_le)
                    .cloned()
                    .unwrap_or_else(|| v.cree_le.to_rfc3339()),
            ),
            ("Format".into(), "SEDA 2.2, archive ZIP".into()),
            ("Taille".into(), format!("{} octets", v.taille_octets)),
            ("Empreinte SHA-256".into(), v.empreinte),
        ];
        if let Some(d) = v.transmis_le {
            lignes.push(("Transmis le".into(), jma(Some(d))));
        }
        if let (Some(r), Some(d)) = (v.accuse_reference, v.accuse_le) {
            lignes.push((
                "Accusé de réception".into(),
                format!("{r} du {}", jma(Some(d))),
            ));
        }
        let mut d = Document::new(meta("Bordereau de versement")).avec_pied("ScolIA prépare les versements ; la conservation définitive revient au service d'archives.");
        d.titre("Bordereau de versement");
        tableau_pdf(&mut d, &lignes);
        d.espace(24.0);
        d.paragraphe("Signature du service versant :");
        d.espace(48.0);
        d.paragraphe("Signature du service d'archives :");
        Ok(d.octets())
    }

    pub async fn archives_transmettre(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        le: NaiveDate,
    ) -> Result<VersementDto, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationVisaSaisir)
            .await?;
        if le > self.aujourdhui_etablissement(etab).await? {
            return Err(EntDbError::SaisieInvalide(
                "la date ne peut pas être dans le futur",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        if lire(&mut tx, etab, id, true).await?.etat != "prepare" {
            return Err(EntDbError::ConflitDossier(
                "ce versement est déjà transmis, accepté ou annulé",
            ));
        }
        sqlx::query("UPDATE arc_versement SET etat = 'transmis', transmis_le = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(le)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v = lire(&mut tx, etab, id, false).await?;
        tx.commit().await?;
        Ok(v)
    }

    /// RGP-278 — accusé de réception : il ouvre l'élimination locale (RGP-279).
    pub async fn archives_accuser(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        reference: &str,
        le: NaiveDate,
        piece: Option<FichierRecu>,
    ) -> Result<VersementDto, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationVisaSaisir)
            .await?;
        if !(2..=120).contains(&reference.trim().chars().count()) {
            return Err(EntDbError::SaisieInvalide(
                "référence de l'accusé : 2 à 120 caractères",
            ));
        }
        if le > self.aujourdhui_etablissement(etab).await? {
            return Err(EntDbError::SaisieInvalide(
                "la date ne peut pas être dans le futur",
            ));
        }
        let piece = match piece {
            None => None,
            Some(f) => Some(
                self.conservation_deposer_piece(etab, acteur, "accuse", f)
                    .await?,
            ),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let v = lire(&mut tx, etab, id, true).await?;
        if v.etat != "transmis" {
            return Err(EntDbError::ConflitDossier(
                "notez d'abord la transmission de ce versement",
            ));
        }
        if v.transmis_le.is_some_and(|t| le < t) {
            return Err(EntDbError::SaisieInvalide(
                "l'accusé ne précède pas la transmission",
            ));
        }
        sqlx::query(
            "UPDATE arc_versement SET etat = 'accuse', accuse_reference = $3, accuse_le = $4, accuse_piece_id = $5, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(reference.trim())
        .bind(le)
        .bind(piece)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Remis et accepté : la copie nominative n'a plus de raison d'être ici. Bordereau, empreinte et accusé restent.
        retirer_paquet(&mut tx, etab, id).await?;
        let v = lire(&mut tx, etab, id, false).await?;
        tx.commit().await?;
        let _ = self.conservation_retirer_fichiers(etab).await;
        Ok(v)
    }

    pub async fn archives_annuler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        motif: &str,
    ) -> Result<VersementDto, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationVisaSaisir)
            .await?;
        if !(3..=500).contains(&motif.trim().chars().count()) {
            return Err(EntDbError::SaisieInvalide(
                "motif : entre 3 et 500 caractères",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        if !matches!(
            lire(&mut tx, etab, id, true).await?.etat.as_str(),
            "prepare" | "transmis"
        ) {
            return Err(EntDbError::ConflitDossier(
                "un versement accepté ou annulé ne change plus",
            ));
        }
        sqlx::query("UPDATE arc_versement SET etat = 'annule', annule_motif = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(motif.trim())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        // Le paquet nominatif d'un versement annulé quitte le stockage.
        retirer_paquet(&mut tx, etab, id).await?;
        let v = lire(&mut tx, etab, id, false).await?;
        tx.commit().await?;
        let _ = self.conservation_retirer_fichiers(etab).await;
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifeste_seda_echappe_et_relie_chaque_piece() {
        let p = Paquet {
            id: Uuid::nil(),
            titre: "Dossiers <A & B>".into(),
            description: "deux".into(),
            uai: "0760000A".into(),
            service: "Archives départementales".into(),
            dossiers: vec![Dossier {
                titre: "Dossier de X".into(),
                du: NaiveDate::from_ymd_opt(2020, 9, 1),
                au: None,
            }],
            pieces: vec![Piece {
                dossier: 0,
                titre: "Fiche".into(),
                nom: "f.pdf".into(),
                mime: "application/pdf",
                octets: b"abc".to_vec(),
            }],
        };
        let m = manifeste(
            &p,
            DateTime::<Utc>::from_timestamp(1_800_000_000, 0).unwrap(),
        );
        assert!(m.contains("Dossiers &lt;A &amp; B&gt;") && !m.contains("<A & B>"));
        assert!(
            m.contains("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"),
            "empreinte de « abc »"
        );
        assert_eq!(
            m.matches("GOT0").count(),
            2,
            "le groupe d'objets et sa référence"
        );
        // Pour le contrôle hors ligne sur le schéma officiel.
        if let Ok(f) = std::env::var("ENT_SEDA_SORTIE") {
            std::fs::write(f, m).unwrap();
        }
    }

    #[test]
    fn le_tableur_ne_contient_jamais_de_formule() {
        assert_eq!(cellule("=1+1"), "\"'=1+1\"");
        assert_eq!(cellule("O\"Brien"), "\"O\"\"Brien\"");
    }
}
