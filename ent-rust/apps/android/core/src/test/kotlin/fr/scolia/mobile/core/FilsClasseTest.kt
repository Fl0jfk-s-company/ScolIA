package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Fils de classe et de délégués (M8b). */
class FilsClasseTest {
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    @Test
    fun personnelEtElevesMaisPasLesFamilles() {
        assertTrue(Capacites.espacePour(me("prof"), emptyList()).contient(FilsClasse.MODULE))
        assertTrue(Capacites.espacePour(me("eleve", "x1"), emptyList()).contient(FilsClasse.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(FilsClasse.MODULE))
    }

    @Test
    fun saisieControleeAvantEnvoi() {
        assertNotNull(FilsClasse.erreurMessage("   "))
        assertNotNull(FilsClasse.erreurMessage("a".repeat(FilsClasse.CORPS_MAX + 1)))
        assertNull(FilsClasse.erreurMessage("Bonjour"))
        assertEquals(FilsClasse.intentionEnvoi("f", " a "), FilsClasse.intentionEnvoi("f", "a"))
    }
}
