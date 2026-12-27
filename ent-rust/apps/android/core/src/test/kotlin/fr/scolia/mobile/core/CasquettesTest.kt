package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/** Changer d'espace dans la même session (personnels, socle 6, P12). */
class CasquettesTest {
    private val prof = Casquette("principale", "Espace professeur", active = true)
    private val parent = Casquette("parent", "Espace parent")

    @Test
    fun seuls_les_autres_espaces_se_proposent() {
        assertEquals(listOf(parent), Casquettes.autres(CasquettesSession(listOf(prof, parent))))
        assertTrue(Casquettes.autres(CasquettesSession(listOf(prof))).isEmpty())
        assertTrue(Casquettes.autres(CasquettesSession()).isEmpty())
        assertEquals("Passer dans : Espace parent", Casquettes.action(parent))
    }

    @Test
    fun contrat() = runTest {
        ContratModule.verifier(
            "casquettes",
            mapOf(
                "casquettes" to { c -> assertEquals(1, Casquettes.autres(c.casquettes()).size) },
                "basculer" to { c -> assertEquals("parent", c.basculerCasquette("parent").casquettes.single { it.active }.code) },
            ),
        )
    }
}
