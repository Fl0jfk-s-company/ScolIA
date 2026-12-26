package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals

class PlanningServiceTest {
    private fun e(id: String, etat: String, place: String?) = EchangeService(
        id, etat, "2027-01-04", demandeur = "A", receveur = "B", posteCede = "Étude", maPlace = place,
    )

    @Test
    fun lesEchangesAAccepterViennentDAbord() {
        val l = PlanningService.miens(listOf(e("1", "valide", "receveur"), e("2", "demande", null), e("3", "demande", "receveur")))
        assertEquals(listOf("3", "1"), l.map { it.id })
        assertEquals("A cède à B : Étude du 04/01/2027", PlanningService.texte(l[0]))
    }
}
