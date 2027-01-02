//! Manques comptabilité du 29/12, lot A : propre compte de famille et second regard sur un crédit saisi à la main.

use ent_types::paiements_recouvrement::CreerCreditBody;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt};
use crate::tests_paiements_p3::{annee_alea, compta, d, famille, labo, PARENT};

fn caution(foyer: Uuid) -> CreerCreditBody {
    CreerCreditBody {
        foyer_id: foyer,
        origine: "caution".into(),
        montant_centimes: 3_000,
        motif: "Caution restituée".into(),
    }
}

async fn lier(ent: &PgEnt, etab: Uuid, foyer: Uuid, user: Uuid) {
    sqlx::query(
        "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, foyer_id, lien)
         SELECT $1, $2, l.eleve_id, $3, l.foyer_id, 'autre' FROM ent_eleve_lien l
          WHERE l.etablissement_id = $2 AND l.foyer_id = $4 LIMIT 1",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(user)
    .bind(foyer)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

#[tokio::test]
async fn un_personnel_n_agit_pas_sur_le_compte_de_sa_famille() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let f = famille(
        &ent,
        &c,
        c.parent_lea.user_id,
        &[(1, 5_000, d(annee_alea(), 3, 5))],
    )
    .await;
    lier(&ent, etab, f.foyer, gu).await;
    let r = ent
        .creer_credit_for_actor(etab, gu, gr, &caution(f.foyer))
        .await;
    assert!(
        matches!(r, Err(EntDbError::ConflitDossier(m)) if m.contains("sa propre famille") || m.contains("celui d'un proche")),
        "{r:?}"
    );
}

#[tokio::test]
async fn un_credit_manuel_attend_un_second_regard() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (gu, gr) = compta(&c);
    let lea = c.parent_lea.user_id;
    let f = famille(&ent, &c, lea, &[(1, 5_000, d(annee_alea(), 3, 5))]).await;
    crate::tests_paiements_securite_643::caution_recue(&ent, &c, f.foyer, 3_000).await;
    let credit = ent
        .creer_credit_for_actor(etab, gu, gr, &caution(f.foyer))
        .await
        .unwrap();
    assert!(credit.attend_second_regard);
    let corps = ent_types::paiements_recouvrement::DemanderRemboursementBody {
        mode: "cheque".into(),
        montant_centimes: None,
    };
    assert!(ent
        .demander_remboursement_famille(etab, lea, PARENT, credit.id, &corps)
        .await
        .is_err());
    assert!(
        ent.valider_credit_for_actor(etab, gu, gr, credit.id)
            .await
            .is_err(),
        "le créateur ne valide pas"
    );
    crate::tests_paiements_securite_643::valider_credit_manuel(&ent, &c, credit.id, gu).await;
    assert!(ent
        .demander_remboursement_famille(etab, lea, PARENT, credit.id, &corps)
        .await
        .is_ok());
}
