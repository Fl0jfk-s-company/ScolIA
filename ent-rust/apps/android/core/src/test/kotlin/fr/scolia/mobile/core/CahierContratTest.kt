package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlinx.coroutines.test.runTest

/** Cahier de textes (socle 20, C11) : les séances et leur contenu, lus par le vrai client. */
class CahierContratTest {
    @Test
    fun `la plage couvre quinze jours avant et apres`() {
        assertEquals("/cahier/seances?du=2027-02-22&au=2027-03-22", Chemins.cahierSeances("2027-03-08"))
        assertEquals("/cahier/mon-cahier?du=2027-02-22&au=2027-03-22&eleve_id=e1", Chemins.cahierEleve("e1", "2027-03-08"))
    }

    @Test
    fun `les fixtures du contrat sont decodees par le vrai client`() = runTest {
        ContratModule.verifier(
            "cahier",
            mapOf(
                "mon_cahier" to { c -> c.cahierEleve("e1", "2027-03-08") },
                "seances" to { c -> c.cahierSeances("2027-03-08") },
            ),
        )
    }
}
