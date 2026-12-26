package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test

/** Contrat du module prévention : chaque fixture de `contrat/mobile/prevention/` est jouée par le vrai client. */
class ContratPreventionTest {
    @Test
    fun fixtures() = runTest {
        ContratModule.verifier(
            "prevention",
            mapOf(
                "famille" to { c -> c.preventionFamille() },
                "opposition" to { c -> c.preventionOpposer("c1", "e1", true, "k") },
                "retrait" to { c -> c.preventionOpposer("c1", "e1", false, "k") },
                "campagnes" to { c -> c.preventionCampagnes() },
                "campagne" to { c -> c.preventionCampagne("c1") },
                "seance_etat" to { c -> c.preventionNoterSeance("s1", EtatSeancePreventionBody("faite", 20, 1, 0), "k") },
            ),
        )
    }
}
