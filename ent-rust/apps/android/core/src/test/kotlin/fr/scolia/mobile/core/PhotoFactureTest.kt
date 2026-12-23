package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Photo de facture, mobile (socle 48, CG-M1) : corps envoyé, limites, droits, fixtures du contrat. */
class PhotoFactureTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    @Test
    fun le_depot_envoie_la_photo_en_base64_avec_le_canal_mobile() = runTest {
        val s = FauxServeur(mapOf("POST /comptabilite/pieces" to ReponseHttp(201, """{"id":"p1","numero":"PE-1","etat":"a_valider","alertes":0}""")))
        val corps = PhotoFacture.corps("photo.jpg", byteArrayOf(1, 2, 3), "facture")!!
        val p = client(s).deposerPieceFacture(corps, "k1")
        assertEquals("PE-1", p.numero)
        val envoye = s.recues.last().corps!!
        assertTrue(envoye.contains("\"canal\":\"mobile\""))
        assertTrue(envoye.contains("\"contenu_base64\":\"AQID\""))
    }

    @Test
    fun les_limites_et_l_intention() {
        assertNull(PhotoFacture.corps("a.jpg", ByteArray(0), "facture"))
        assertNull(PhotoFacture.corps("a.jpg", ByteArray(PhotoFacture.OCTETS_MAX + 1), "facture"))
        assertNull(PhotoFacture.corps("a.jpg", byteArrayOf(1), "inconnu"))
        val a = PhotoFacture.corps("a.jpg", byteArrayOf(1), "facture")!!
        val b = PhotoFacture.corps("b.jpg", byteArrayOf(1), "facture")!!
        val c = PhotoFacture.corps("a.jpg", byteArrayOf(2), "facture")!!
        assertEquals(PhotoFacture.intention(a), PhotoFacture.intention(b))
        assertNotEquals(PhotoFacture.intention(a), PhotoFacture.intention(c))
        assertEquals(1, PhotoFacture.echantillon(4000, 3000))
        assertEquals(2, PhotoFacture.echantillon(8000, 6000))
        assertTrue(PhotoFacture.message(PieceDeposee("p", "PE-2", "quarantaine")).contains("quarantaine"))
    }

    @Test
    fun les_types_sont_ceux_que_le_serveur_accepte() {
        assertEquals(listOf("facture", "releve", "autre"), PhotoFacture.TYPES.map { it.first })
    }

    @Test
    fun la_photo_se_montre_selon_les_droits() {
        fun me(role: String) = Me("u1", "x@y.fr", "e1", role, null)
        assertTrue(Capacites.espacePour(me("compta"), listOf(Droit("factures_fournisseurs.deposer", "etablissement"))).contient(PhotoFacture.MODULE))
        assertFalse(Capacites.espacePour(me("direction"), listOf(Droit("factures_fournisseurs.valider", "etablissement"))).contient(PhotoFacture.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(PhotoFacture.MODULE))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "photo_facture",
            mapOf("deposer" to { c -> c.deposerPieceFacture(DeposerPieceMobileBody("p.jpg", "AQID")) }),
        )
    }
}
