//! Les vides du poste comptable et des bourses : relevé bancaire à rapprocher, caisse d'accueil avec son écart,
//! notes de frais à chaque état, échéances des bourses versées aux familles. Tout passe par les services métier ;
//! un second passage ne recrée rien.

use crate::{ErreurDemo, Jeu};
use chrono::{NaiveDate, Utc};
use ent_auth::{Action, Portee};
use ent_db::{Droit, PgEnt, RoleSaisie};
use ent_types::comptabilite::{
    ComptageCaisseBody, CreerCaisseBody, ImporterReleveBody, OperationCaisseBody,
};
use ent_types::comptabilite_notes_frais::{
    CreerNoteFraisBody, DecisionNoteFraisBody, FiltreNotesFrais, LigneNoteFraisBody,
    SoumettreNoteFraisBody,
};
use uuid::Uuid;

/// Ce qui a été créé ; `refus` liste les gestes qu'un service a refusés (le chargement continue).
#[derive(Debug, Default)]
pub struct BilanFinances {
    pub mouvements: i32,
    pub rapproches: bool,
    pub caisse: bool,
    pub notes: usize,
    pub echeances: usize,
    pub refus: Vec<String>,
}

const ADMIN: &str = "admin";
const ROLE_AGENT: &str = "Notes de frais (démo)";

fn euros(centimes: i64) -> String {
    let signe = if centimes < 0 { "-" } else { "" };
    format!(
        "{signe}{}.{:02}",
        centimes.unsigned_abs() / 100,
        centimes.unsigned_abs() % 100
    )
}

/// Date du jeu ramenée à aujourd'hui au plus : les services refusent une opération future.
fn date_passee(v: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(v, "%Y-%m-%d")
        .ok()
        .map(|d| d.min(Utc::now().date_naive()))
}

/// Fichier 46 → CSV `date;libelle;montant` que l'import de relevé sait lire.
pub(crate) fn releve_csv(dates: &[&str], libelles: &[&str], montants: &[&str]) -> String {
    let mut csv = String::from("date;libelle;montant\n");
    for i in 0..dates.len() {
        if let Ok(m) = montants[i].parse::<i64>() {
            csv.push_str(&format!(
                "{};{};{}\n",
                dates[i],
                libelles[i].replace(';', ","),
                euros(m)
            ));
        }
    }
    csv
}

pub async fn charger_finances(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<BilanFinances, ErreurDemo> {
    let mut b = BilanFinances::default();
    releve(ent, jeu, etab, admin, &mut b).await;
    caisse(ent, jeu, etab, admin, &mut b).await;
    notes_de_frais(ent, jeu, etab, admin, &mut b).await;
    echeances(ent, etab, admin, &mut b).await;
    Ok(b)
}

async fn releve(ent: &PgEnt, jeu: &Jeu, etab: Uuid, admin: Uuid, b: &mut BilanFinances) {
    let Some(t) = jeu.tables.get("46_releve_bancaire") else {
        return;
    };
    let compte = match ent.cg_comptes_bancaires_a(etab, admin, ADMIN).await {
        Ok(c) => c.into_iter().find(|c| c.actif).map(|c| c.id),
        Err(e) => {
            b.refus.push(format!("comptes bancaires : {e}"));
            return;
        }
    };
    let Some(compte) = compte else {
        b.refus
            .push("relevé : aucun compte bancaire de trésorerie".into());
        return;
    };
    let corps = ImporterReleveBody {
        format: "csv".into(),
        contenu: releve_csv(
            &t.colonne("date"),
            &t.colonne("libelle"),
            &t.colonne("montant_centimes"),
        ),
    };
    match ent
        .cg_importer_releve_a(etab, admin, ADMIN, compte, &corps, Utc::now())
        .await
    {
        Ok(r) => b.mouvements = r.nb_nouveaux,
        Err(e) => {
            b.refus.push(format!("relevé : {e}"));
            return;
        }
    }
    if b.mouvements > 0 {
        match ent
            .cg_rapprocher_auto_a(etab, admin, ADMIN, compte, Utc::now())
            .await
        {
            Ok(_) => b.rapproches = true,
            Err(e) => b.refus.push(format!("rapprochement automatique : {e}")),
        }
    }
}

/// Caisse d'accueil : le fond, les recettes, puis un comptage qui fait apparaître l'écart du fichier 92c.
async fn caisse(ent: &PgEnt, jeu: &Jeu, etab: Uuid, admin: Uuid, b: &mut BilanFinances) {
    const NOM: &str = "Caisse de l'accueil";
    let Some(t) = jeu.tables.get("92c_regie_controles") else {
        return;
    };
    let ecarts = t.colonne("ecart_centimes");
    let Some((i, ecart)) = ecarts
        .iter()
        .enumerate()
        .find_map(|(i, e)| e.parse::<i64>().ok().filter(|e| *e != 0).map(|e| (i, e)))
    else {
        return;
    };
    let theorique = t.colonne("solde_theorique_centimes")[i]
        .parse::<i64>()
        .unwrap_or(0);
    let Some(jour) = date_passee(t.colonne("date")[i]) else {
        return;
    };
    match ent.cg_caisses_a(etab, admin, ADMIN).await {
        Ok(c) if c.iter().any(|c| c.libelle == NOM) => return,
        Ok(_) => {}
        Err(e) => {
            b.refus.push(format!("caisses : {e}"));
            return;
        }
    }
    let caisse = match ent
        .cg_creer_caisse_a(
            etab,
            admin,
            ADMIN,
            &CreerCaisseBody {
                libelle: NOM.into(),
                compte_numero: "530000".into(),
                plafond_centimes: 120_000,
            },
            Utc::now(),
        )
        .await
    {
        Ok(c) => c.id,
        Err(e) => {
            b.refus.push(format!("caisse : {e}"));
            return;
        }
    };
    let fond = 15_000.min(theorique);
    for (montant, libelle, piece) in [
        (fond, "Fond de caisse", "FOND"),
        (
            theorique - fond,
            "Photocopies, carnets et badges",
            "REC-CUMUL",
        ),
    ] {
        if montant <= 0 {
            continue;
        }
        let op = OperationCaisseBody {
            date_operation: jour,
            sens: "entree".into(),
            montant_centimes: montant,
            libelle: libelle.into(),
            piece_ref: Some(piece.into()),
        };
        if let Err(e) = ent
            .cg_operation_caisse_a(etab, admin, ADMIN, caisse, &op, Utc::now())
            .await
        {
            b.refus.push(format!("opération de caisse : {e}"));
            return;
        }
    }
    let comptage = ComptageCaisseBody {
        date_comptage: jour,
        solde_compte_centimes: theorique + ecart,
        motif_ecart: Some("Écart constaté au contrôle, à justifier".into()),
    };
    match ent
        .cg_comptage_caisse_a(etab, admin, ADMIN, caisse, &comptage, Utc::now())
        .await
    {
        Ok(_) => b.caisse = true,
        Err(e) => b.refus.push(format!("comptage de caisse : {e}")),
    }
}

/// Droit « demander un achat » pour les agents qui déposent des notes de frais.
async fn role_agent(ent: &PgEnt, etab: Uuid, admin: Uuid) -> Result<Uuid, String> {
    let roles = ent
        .list_roles_for_actor(etab, admin, ADMIN)
        .await
        .map_err(|e| format!("rôles : {e}"))?;
    if let Some(r) = roles.iter().find(|r| r.nom == ROLE_AGENT) {
        return Ok(r.id);
    }
    ent.creer_role_for_actor(
        etab,
        admin,
        ADMIN,
        RoleSaisie {
            nom: ROLE_AGENT.into(),
            description: Some("Rôle de démonstration".into()),
            modele: None,
            droits: vec![Droit {
                action: Action::AchatsDemander,
                portee: Portee::Etablissement,
                cibles: vec![],
            }],
        },
    )
    .await
    .map(|r| r.id)
    .map_err(|e| format!("rôle des notes de frais : {e}"))
}

/// Les notes de novembre et décembre du fichier 91b : brouillon, soumise, validée ou refusée. Les lignes sont des
/// trajets (le barème du service chiffre le montant), qui ne demandent pas de justificatif.
async fn notes_de_frais(ent: &PgEnt, jeu: &Jeu, etab: Uuid, admin: Uuid, b: &mut BilanFinances) {
    let (Some(t), Some(comptes)) = (
        jeu.tables.get("91b_ndf_notes"),
        jeu.tables.get("14_comptes"),
    ) else {
        return;
    };
    let role = match role_agent(ent, etab, admin).await {
        Ok(r) => r,
        Err(e) => {
            b.refus.push(e);
            return;
        }
    };
    let (sujets, courriels, mdps) = (
        comptes.colonne("sujet_id"),
        comptes.colonne("courriel"),
        comptes.colonne("mot_de_passe_demo"),
    );
    let (agents, mois, objets, statuts, totaux, motifs) = (
        t.colonne("agent_id"),
        t.colonne("mois"),
        t.colonne("objet"),
        t.colonne("statut"),
        t.colonne("total_centimes"),
        t.colonne("motif_refus"),
    );
    for i in 0..agents.len() {
        if mois[i].ends_with("-10") {
            continue;
        }
        let Some(c) = sujets.iter().position(|s| *s == agents[i]) else {
            continue;
        };
        let session = match ent.login(courriels[c], mdps[c], etab).await {
            Ok(s) => s,
            Err(e) => {
                b.refus.push(format!("connexion d'un agent : {e}"));
                continue;
            }
        };
        let (agent, profil) = (session.user_id, session.role.as_str());
        let _ = ent
            .attribuer_role_for_actor(etab, admin, ADMIN, role, agent, None)
            .await;
        match ent
            .cg_notes_frais_a(etab, agent, profil, &FiltreNotesFrais::default())
            .await
        {
            Ok(n) if n.iter().any(|n| n.objet == objets[i]) => continue,
            Ok(_) => {}
            Err(e) => {
                b.refus.push(format!("notes de frais : {e}"));
                continue;
            }
        }
        let Some(jour) = date_passee(&format!("{}-10", mois[i])) else {
            continue;
        };
        // Environ 0,60 € par kilomètre : le montant exact revient au barème.
        let distance = (totaux[i].parse::<i64>().unwrap_or(3000) / 60).clamp(5, 1000);
        let corps = CreerNoteFraisBody {
            objet: objets[i].into(),
            lignes: vec![LigneNoteFraisBody {
                date_depense: Some(jour),
                nature: "kilometrique".into(),
                libelle: "Déplacement professionnel".into(),
                montant_ttc_centimes: None,
                tva_bp: None,
                compte_numero: None,
                trajet: Some("Aurenceville – académie, aller et retour".into()),
                distance_km: i32::try_from(distance).ok(),
                cv_fiscaux: Some(5),
                justificatif_objet_id: None,
            }],
        };
        let note = match ent
            .cg_creer_note_frais_a(etab, agent, profil, &corps, Utc::now())
            .await
        {
            Ok(n) => n.note.id,
            Err(e) => {
                b.refus.push(format!("note de frais : {e}"));
                continue;
            }
        };
        b.notes += 1;
        if statuts[i] == "brouillon" {
            continue;
        }
        if let Err(e) = ent
            .cg_soumettre_note_frais_a(
                etab,
                agent,
                profil,
                note,
                &SoumettreNoteFraisBody {
                    derogation_plafond_motif: None,
                },
                Utc::now(),
            )
            .await
        {
            b.refus.push(format!("soumission : {e}"));
            continue;
        }
        let suite = match statuts[i] {
            "payee" => ent
                .cg_valider_note_frais_a(etab, admin, ADMIN, note, Utc::now())
                .await
                .map(|_| ()),
            "refusee" => ent
                .cg_decider_note_frais_a(
                    etab,
                    admin,
                    ADMIN,
                    note,
                    false,
                    &DecisionNoteFraisBody {
                        motif: Some(motifs[i].into()),
                    },
                    Utc::now(),
                )
                .await
                .map(|_| ()),
            _ => Ok(()),
        };
        if let Err(e) = suite {
            b.refus.push(format!("décision sur une note : {e}"));
        }
    }
}

async fn echeances(ent: &PgEnt, etab: Uuid, admin: Uuid, b: &mut BilanFinances) {
    let campagnes = match ent.bourses_campagnes_for_actor(etab, admin, ADMIN).await {
        Ok(c) => c,
        Err(e) => {
            b.refus.push(format!("campagnes de bourses : {e}"));
            return;
        }
    };
    for c in campagnes {
        let dossiers = match ent
            .bourses_dossiers_for_actor(etab, admin, ADMIN, c.id, Some("accordee".into()))
            .await
        {
            Ok(d) => d,
            Err(e) => {
                b.refus.push(format!("dossiers de bourses : {e}"));
                continue;
            }
        };
        for d in dossiers {
            if d.mode_versement.as_deref() != Some("famille") {
                continue;
            }
            // Un dossier déjà échéancé est refusé par le service : rien à signaler au second passage.
            if let Ok(e) = ent
                .bourses_echeances_generer_for_actor(etab, admin, ADMIN, d.id)
                .await
            {
                b.echeances += e.len();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn releve_en_csv_garde_le_signe_et_les_centimes() {
        let csv = releve_csv(
            &["2026-11-30", "2026-11-29"],
            &["Frais de tenue ; novembre", "Commission"],
            &["-1850", "-620"],
        );
        assert_eq!(
            csv,
            "date;libelle;montant\n2026-11-30;Frais de tenue , novembre;-18.50\n2026-11-29;Commission;-6.20\n"
        );
    }
}
