package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Factures fournisseurs à viser, mobile (socle 48, CG-M1) : décodage, requêtes émises, règles d'écran, droits. */
class FacturesAViserTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val liste = """[{"annulee_motif":null,"bap_1_le":null,"bap_1_par_user_id":null,"bap_2_le":null,"bap_2_par_user_id":null,"blocage_detail":null,"blocage_motif":null,"commande_id":"00000000-0000-4000-8000-000000000104","contrat_id":null,"date_echeance":"2027-01-31","date_facture":"2026-12-15","depose_le":"2026-12-15T09:00:00Z","depose_par_user_id":"00000000-0000-4000-8000-000000000102","ecriture_id":null,"etat":"rapprochee","facture_origine_id":null,"fournisseur_id":"00000000-0000-4000-8000-000000000105","fournisseur_nom":"Papeterie du centre","fournisseur_numero":"F-0001","iban_imprime_masque":null,"id":"00000000-0000-4000-8000-000000000106","nature":"facture","niveau_bap":"comptable","numero":"FF-2026-0012","piece_reference":null,"reference_fournisseur":"F-9981","total_ht_centimes":12504,"total_ttc_centimes":15005,"total_tva_centimes":2501}]"""
    private val detail = """{"decisions":[],"facture":{"annulee_motif":null,"bap_1_le":null,"bap_1_par_user_id":null,"bap_2_le":null,"bap_2_par_user_id":null,"blocage_detail":null,"blocage_motif":null,"commande_id":"00000000-0000-4000-8000-000000000104","contrat_id":null,"date_echeance":"2027-01-31","date_facture":"2026-12-15","depose_le":"2026-12-15T09:00:00Z","depose_par_user_id":"00000000-0000-4000-8000-000000000102","ecriture_id":null,"etat":"rapprochee","facture_origine_id":null,"fournisseur_id":"00000000-0000-4000-8000-000000000105","fournisseur_nom":"Papeterie du centre","fournisseur_numero":"F-0001","iban_imprime_masque":null,"id":"00000000-0000-4000-8000-000000000106","nature":"facture","niveau_bap":"comptable","numero":"FF-2026-0012","piece_reference":null,"reference_fournisseur":"F-9981","total_ht_centimes":12504,"total_ttc_centimes":15005,"total_tva_centimes":2501},"lignes":[{"commande_ligne_id":null,"compte_numero":"606400","designation":"Ramettes de papier","id":"00000000-0000-4000-8000-000000000107","ordre":1,"prix_unitaire_ht_centimes":1250,"quantite":10,"total_ht_centimes":12500,"total_tva_centimes":2500,"tva_bp":2000}],"litiges":[],"rapprochement":{"accepte_le":null,"accepte_motif":null,"accepte_par_user_id":null,"calcule_le":"2026-12-15T09:01:00Z","dans_tolerance":true,"ecart_prix_centimes":4,"lignes_hors_commande":0,"lignes_non_recues":0,"resultat":"ecart","tolerance_centimes":50}}"""

    @Test
    fun le_visa_envoie_le_bon_a_payer_et_le_litige_son_motif() = runTest {
        val s = FauxServeur(mapOf(
            "GET /comptabilite/achats/factures?etat=rapprochee" to ReponseHttp(200, liste),
            "GET /comptabilite/achats/factures/00000000-0000-4000-8000-000000000106" to ReponseHttp(200, detail),
            "POST /comptabilite/achats/factures/00000000-0000-4000-8000-000000000106/bon-a-payer" to ReponseHttp(200, detail.replace("\"rapprochee\"", "\"bon_a_payer\"")),
            "POST /comptabilite/achats/factures/00000000-0000-4000-8000-000000000106/litige" to ReponseHttp(200, detail.replace("\"rapprochee\"", "\"litige\"")),
        ))
        val c = client(s)
        val f = c.facturesAViser("rapprochee").single()
        assertTrue(FacturesAViser.visable(f))
        assertEquals("Bon à payer", FacturesAViser.libelleVisa(f))
        val d = c.detailFactureAViser(f.id)
        assertEquals(1, d.lignes.size)
        assertEquals("Écart de 0,04 € avec la commande (dans la tolérance)", FacturesAViser.libelleRapprochement(d.rapprochement!!))
        assertEquals("bon_a_payer", c.bonAPayerFacture(f.id, "k1").facture.etat)
        assertEquals("litige", c.ouvrirLitigeFacture(f.id, FacturesAViser.litige(" prix non conforme ")!!, "k2").facture.etat)
        assertTrue(s.recues.last().corps!!.contains("\"motif\":\"prix non conforme\""))
    }

    @Test
    fun les_regles_d_ecran_restent_simples() {
        assertNull(FacturesAViser.litige("  ab "))
        assertEquals(500, FacturesAViser.litige("x".repeat(900))!!.motif.length)
        val f = FactureAViser("1", "FF-1", "avoir", "F", totalTtcCentimes = 1250, etat = "bon_a_payer_1")
        assertEquals("-12,50 €", FacturesAViser.montant(f))
        assertEquals("Visa de la direction : bon à payer", FacturesAViser.libelleVisa(f))
        assertFalse(FacturesAViser.visable(f.copy(etat = "payee")))
        assertEquals("15/12/2026", FacturesAViser.jour("2026-12-15"))
    }

    @Test
    fun les_factures_se_montrent_selon_les_droits() {
        fun me(role: String) = Me("u1", "x@y.fr", "e1", role, null)
        assertTrue(Capacites.espacePour(me("compta"), listOf(Droit("factures_fournisseurs.valider", "etablissement"))).contient(FacturesAViser.MODULE))
        assertTrue(Capacites.espacePour(me("direction"), listOf(Droit("budget.voter", "etablissement"))).contient(FacturesAViser.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("achats.receptionner", "etablissement"))).contient(FacturesAViser.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(FacturesAViser.MODULE))
        assertEquals("/comptabilite/achats/factures", FacturesAViser.PREFIXE_CHEMINS)
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "factures_a_viser",
            mapOf(
                "factures" to { c -> c.facturesAViser("rapprochee") },
                "detail_facture" to { c -> c.detailFactureAViser("f1") },
                "bon_a_payer" to { c -> c.bonAPayerFacture("f1") },
                "litige" to { c -> c.ouvrirLitigeFacture("f1", OuvrirLitigeAViserBody("motif")) },
            ),
        )
    }
}
