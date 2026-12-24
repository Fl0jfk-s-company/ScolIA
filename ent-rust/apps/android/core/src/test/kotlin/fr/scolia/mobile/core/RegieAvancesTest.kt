package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Régie d'avances (socle 48, CG4b) : fixtures `contrat/mobile/regie_avances/`, chemins, corps, visibilité et règles de saisie. */
class RegieAvancesTest {
    private val dossier: File = File(System.getProperty("scolia.contrat") ?: "../../../contrat/mobile", "regie_avances").canonicalFile

    private fun fixture(nom: String): String = File(dossier, "$nom.json").readText()

    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    @Test
    fun regies_et_depenses_se_decodent() = runTest {
        val s = FauxServeur(
            mapOf(
                "GET /comptabilite/regies" to ReponseHttp(200, fixture("regies")),
                "GET /comptabilite/regies/depenses?regie_id=r%201" to ReponseHttp(200, fixture("depenses")),
            ),
        )
        val c = client(s)
        val r = c.regiesAvances().single()
        assertEquals("260,00 €", RegieAvances.euros(r.especesAttenduesCentimes))
        assertTrue(RegieAvances.alerte(r)!!.contains("48 h"))
        val d = c.depensesRegie("r 1").single()
        assertEquals("Justificatif attendu", RegieAvances.libelleEtat(d.etat))
        assertEquals("Papeterie — justificatif en retard", RegieAvances.detail(d))
        assertTrue(RegieAvances.justifiable(d))
    }

    @Test
    fun saisie_et_depot_du_justificatif() = runTest {
        val s = FauxServeur(
            mapOf(
                "POST /comptabilite/regies/r%201/depenses" to ReponseHttp(201, fixture("depenses").trim().removePrefix("[").removeSuffix("]")),
                "POST /comptabilite/regies/depenses/d%201/justificatif" to ReponseHttp(200, fixture("depenses").trim().removePrefix("[").removeSuffix("]")),
            ),
        )
        val c = client(s)
        val photo = FichierRegieBody("ticket.jpg", "image/jpeg", RegieAvances.encoder(byteArrayOf(1, 2, 3)))
        c.saisirDepenseRegie("r 1", SaisirDepenseRegieBody("2026-12-14", 1250, "Craies", null, photo), "k1")
        c.deposerJustificatifRegie("d 1", photo, "k2")
        assertEquals(2, s.recues.size)
        assertTrue(s.recues[0].corps!!.contains("\"montant_centimes\":1250"))
        assertTrue(s.recues[0].corps!!.contains("\"contenu_base64\":\"AQID\""))
        assertTrue(s.recues[1].corps!!.contains("\"fichier\":{"))
    }

    @Test
    fun montants_et_controles_de_saisie() {
        assertEquals(1250L, RegieAvances.centimes("12,5"))
        assertEquals(1250L, RegieAvances.centimes(" 12.50 € "))
        assertEquals(1200L, RegieAvances.centimes("12"))
        assertNull(RegieAvances.centimes("0"))
        assertNull(RegieAvances.centimes("12,345"))
        assertNull(RegieAvances.centimes("abc"))
        assertTrue(RegieAvances.depenseValide("4", "Craies"))
        assertFalse(RegieAvances.depenseValide("4", "  "))
        assertFalse(RegieAvances.depenseValide("", "Craies"))
    }

    @Test
    fun visible_du_seul_regisseur() {
        val d = DECLARATION_REGIE_AVANCES
        val regisseur = ContexteModule(Profil.PERSONNEL, listOf(Droit("regie.depenser", "etablissement")), false, emptySet())
        assertTrue(d.visiblePour(regisseur))
        assertFalse(d.visiblePour(ContexteModule(Profil.PERSONNEL, emptyList(), false, emptySet())))
        assertFalse(d.visiblePour(ContexteModule(Profil.FAMILLE, listOf(Droit("regie.depenser", "etablissement")), false, emptySet())))
        assertTrue(RegistreModules.declarations.any { it.module == MODULE_REGIE_AVANCES })
        assertTrue(MODULE_REGIE_AVANCES.ordre >= 250)
    }
}
