//! PRS-104 : au-delà du seuil réglé, une alerte à qui suit les accès, une seule par jour ; en deçà ou coupée, rien.

use crate::acces_massifs::CLE_SEUIL;
use crate::acces_traces::{ecrire_trace_tx, ContexteTrace, Perimetre};
use crate::tenant_tx::TenantTx;
use crate::tests_rgpd_g3b2::labo;
use chrono::{TimeZone, Utc};
use uuid::Uuid;

#[tokio::test]
async fn un_acces_massif_est_signale_une_fois_par_jour() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let acteur = cast.prof.user_id;
    let maintenant = Utc.with_ymd_and_hms(2026, 3, 10, 10, 30, 0).unwrap();
    let mut tx = TenantTx::begin(ent.pool(), etab).await.unwrap();
    for _ in 0..3 {
        ecrire_trace_tx(
            &mut tx,
            etab,
            Uuid::new_v4(),
            acteur,
            "prof",
            None,
            "fiche_agent",
            &ContexteTrace {
                perimetre: Perimetre::Dans,
                motif: None,
                personne: Some(Uuid::new_v4()),
            },
            maintenant,
        )
        .await
        .unwrap();
    }
    tx.commit().await.unwrap();
    let regler = |valeur: &'static str| {
        sqlx::query(
            "INSERT INTO ent_param_etab (id, etablissement_id, cle, valeur, updated_by_user_id, updated_at)
             VALUES (gen_random_uuid(), $1, $2, $3, $4, now())
             ON CONFLICT (etablissement_id, cle) DO UPDATE SET valeur = EXCLUDED.valeur",
        )
        .bind(etab)
        .bind(CLE_SEUIL)
        .bind(valeur)
        .bind(acteur)
        .execute(ent.pool_verif())
    };
    let alertes = || {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND kind = 'securite.alerte_acces'",
        )
        .bind(etab)
        .fetch_one(ent.pool_verif())
    };

    // Sous le seuil par défaut, puis coupée : rien.
    assert_eq!(
        ent.acces_massifs_signaler_a(etab, maintenant)
            .await
            .unwrap(),
        0
    );
    regler("0").await.unwrap();
    assert_eq!(
        ent.acces_massifs_signaler_a(etab, maintenant)
            .await
            .unwrap(),
        0
    );
    assert_eq!(alertes().await.unwrap(), 0);

    regler("3").await.unwrap();
    assert_eq!(
        ent.acces_massifs_signaler_a(etab, maintenant)
            .await
            .unwrap(),
        1
    );
    let apres = alertes().await.unwrap();
    assert!(apres > 0, "la direction est prévenue");
    // La même journée, pas de seconde alerte.
    assert_eq!(
        ent.acces_massifs_signaler_a(etab, maintenant)
            .await
            .unwrap(),
        1
    );
    assert_eq!(alertes().await.unwrap(), apres);
}
