package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class AssistantMetiersTest {
    private fun m(domaine: String, cible: String = "aucune", saisie: String? = null) =
        MetierIa(code = "$domaine.x", domaine = domaine, cible = cible, saisie = saisie)

    @Test
    fun regroupeSansChangerLOrdre() {
        val g = AssistantMetiers.parDomaine(listOf(m("A"), m("B"), m("A", "eleve")))
        assertEquals(listOf("A" to 2, "B" to 1), g.map { it.first to it.second.size })
    }

    @Test
    fun exigeLeChoixEtLeTexte() {
        assertNull(AssistantMetiers.demande(m("A", "eleve"), null, ""))
        assertNull(AssistantMetiers.demande(m("A", saisie = "Faits"), null, "  "))
        assertEquals(DemandeMetierIaBody(null, "x"), AssistantMetiers.demande(m("A", saisie = "Faits"), null, " x "))
        assertEquals(DemandeMetierIaBody("id", ""), AssistantMetiers.demande(m("A", "eleve"), "id", "ignoré"))
    }
}
