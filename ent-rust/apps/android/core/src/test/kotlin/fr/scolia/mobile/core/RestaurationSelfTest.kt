package fr.scolia.mobile.core

import java.time.Instant
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Règles d'écran du self sans réseau (socle 40, R10). Le serveur reste juge. */
class RestaurationSelfTest {
    private val etab = "00000000-0000-0000-0000-000000000001"

    private fun liste(servir: Boolean = true): ListeSelf {
        val eleve = EleveSelf(
            eleveId = "e1",
            nom = "Potter",
            prenom = "Harry",
            empreintes = listOf(SelfRestauration.empreintes(etab, "0123456789ABCDEF").first()),
            droits = mapOf("midi" to "du", "soir" to "rien"),
        )
        return ListeSelf(etab, "2026-12-14", "2026-12-14T23:00:00Z", servir, "disponibles", eleves = listOf(eleve))
    }

    @Test
    fun la_carte_est_reconnue_malgre_tirets_et_minuscules() {
        val l = liste()
        assertEquals("e1", SelfRestauration.trouver(l, "01234567-89abcdef")?.eleveId)
        assertNull(SelfRestauration.trouver(l, "FFFFFFFFFFFFFFFF"))
    }

    @Test
    fun verdict_du_puis_deja_passe_puis_sans_droit() {
        val l = liste()
        val e = l.eleves.first()
        assertTrue(SelfRestauration.verdict(l, e, "midi", emptyList()).vert)
        val geste = GesteSelf("g", "midi", "2026-12-14T11:00:00Z", badge = "0123456789ABCDEF")
        assertFalse(SelfRestauration.verdict(l, e, "midi", listOf(geste)).vert)
        assertFalse(SelfRestauration.verdict(l, e, "soir", emptyList()).vert)
        assertFalse(SelfRestauration.verdict(l, null, "midi", emptyList()).vert)
    }

    @Test
    fun les_gestes_de_plus_de_48_heures_sont_ecartes() {
        val j = JournalSelf()
        j.noter(GesteSelf("a", "midi", "2026-12-10T11:00:00Z", badge = "x"))
        j.noter(GesteSelf("b", "midi", "2026-12-14T11:00:00Z", badge = "y"))
        assertEquals(1, j.purgerAnciens(Instant.parse("2026-12-14T12:00:00Z")))
        val autre = JournalSelf().apply { importer(j.exporter()) }
        assertEquals(listOf("b"), autre.enAttente().map { it.id })
    }
}
