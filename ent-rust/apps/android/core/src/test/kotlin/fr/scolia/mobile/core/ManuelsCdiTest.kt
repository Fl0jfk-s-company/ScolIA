package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals

class ManuelsCdiTest {
    @Test
    fun la_phrase_suit_l_etat_de_l_accuse() {
        val a = AccuseManuelsCdi("a", listOf("Maths 5e"), "2027-09-03")
        assertEquals("Le CDI attend votre confirmation depuis le 03/09/2027.", Cdi.phraseAccuse(a))
        assertEquals("Réception confirmée le 05/09/2027", Cdi.phraseAccuse(a.copy(accuseLe = "2027-09-05")))
        assertEquals("cdi-manuels:a", Cdi.intentionManuels("a"))
    }

    @Test
    fun la_reponse_du_serveur_se_decode() {
        val m = kotlinx.serialization.json.Json { ignoreUnknownKeys = true }.decodeFromString(
            ManuelsEleveCdi.serializer(),
            """{"manuels":[{"titre":"Maths 5e","code_barres":"M-1"}],"accuse":{"id":"a","eleve":"X","liste":["Maths 5e"],"demande_le":"2027-09-03","accuse_le":null}}""",
        )
        assertEquals("M-1", m.manuels.single().codeBarres)
        assertEquals(null, m.accuse?.accuseLe)
    }
}
