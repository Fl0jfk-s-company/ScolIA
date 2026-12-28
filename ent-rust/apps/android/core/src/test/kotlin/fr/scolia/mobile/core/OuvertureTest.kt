package fr.scolia.mobile.core

import kotlinx.serialization.json.Json
import org.junit.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Socle 28 : modules fermés, régimes, porte fermée. */
class OuvertureTest {
    private val json = Json { ignoreUnknownKeys = true }
    private fun s(t: String) = json.decodeFromString(SessionPortail.serializer(), t)
    private fun espace() = Capacites.espacePour(Me("u", "x@y.fr", "e", "parent", null, 1, "complete", "passkey", "mobile", false), emptyList())

    @Test
    fun un_module_ferme_quitte_le_menu_le_coeur_reste() {
        val e = espace()
        assertTrue(e.contient(MODULE_CANTINE))
        val apres = Ouverture.appliquer(e, s("""{"modules":{"fermes":["restauration"]}}"""))
        assertFalse(apres.contient(MODULE_CANTINE))
        assertTrue(apres.contient(Module.MESSAGERIE) && apres.contient(Module.PROFIL))
        assertEquals(e, Ouverture.appliquer(e, null))
    }

    @Test
    fun bandeau_du_module_et_lecture_seule() {
        val d = s("""{"modules":{"regimes":[{"code":"evaluations","regime":"doublon"}]}}""")
        assertTrue(Ouverture.bandeau("NOTES", d)!!.startsWith("Doublon"))
        assertNull(Ouverture.bandeau("MESSAGERIE", d))
        assertEquals(Ouverture.LECTURE_SEULE, Ouverture.bandeau("MESSAGERIE", s("""{"modules":{"lecture_seule":true}}""")))
        assertNull(Ouverture.bandeau("NOTES", null))
    }

    @Test
    fun porte_fermee_avec_ou_sans_date() {
        val p = s("""{"porte_fermee":{"message":"Bientôt.","prevue_le":"2027-09-01"}}""").porteFermee!!
        assertTrue(Ouverture.datePrevue(p)!!.contains("2027") || Ouverture.datePrevue(p)!!.contains("septembre"))
        assertNull(Ouverture.datePrevue(PorteFermee("Bientôt.")))
    }

    @Test
    fun chaque_ecran_cite_existe() {
        val connus = RegistreModules.declarations.map { it.module.name }.toSet()
        val cites = connus.filter { Ouverture.moduleServeur(it) != null }
        assertTrue(cites.size >= 45, "un nom d'écran a changé : ${cites.size}")
    }
}
