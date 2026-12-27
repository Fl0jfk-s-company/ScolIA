package fr.scolia.mobile.core

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotEquals
import kotlin.test.assertTrue

class TraductionsTest {
    private fun message(id: Int, etat: String, automatique: Boolean = true) = Message(
        id = "$id", filId = "f", auteurUserId = "a", corps = "x", createdAt = "",
        traduction = Traduction("ar", etat, automatique = automatique),
    )

    @Test fun seulsLesCinqDerniersPartentDOffice() {
        val m = (1..8).map { message(it, "a_faire") } + message(9, "traduite")
        val v = Traductions.aDemander(m, emptySet())
        assertEquals(listOf("8", "7", "6", "5", "4"), v)
        assertTrue(Traductions.aDemander(m, v.toSet()).isEmpty())
        assertTrue(Traductions.aDemander(listOf(message(1, "a_faire", false), message(2, "echec")), emptySet()).isEmpty())
    }

    @Test fun chaqueLangueASesPhrases() {
        for ((l, _) in Traductions.LANGUES.drop(1)) {
            assertNotEquals(Traductions.mention("fr"), Traductions.mention(l))
            assertNotEquals(Traductions.libelles("fr"), Traductions.libelles(l))
            assertNotEquals(
                Traductions.phraseNonTraduit(Traduction("fr", "refusee", motif = "document")),
                Traductions.phraseNonTraduit(Traduction(l, "refusee", motif = "document")),
            )
        }
    }

    @Test fun changerDeLangueGardeLeReste() {
        val p = Json.parseToJsonElement("""{"langue":null,"courrier_papier":true,"joignable":[{"jours":[1]}]}""").jsonObject
        assertEquals("fr", Traductions.langueDe(p))
        val n = Traductions.avecLangue(p, "tr")
        assertEquals("tr", Traductions.langueDe(n))
        assertEquals(p["joignable"], n["joignable"])
        assertEquals(p["courrier_papier"], n["courrier_papier"])
    }
}
