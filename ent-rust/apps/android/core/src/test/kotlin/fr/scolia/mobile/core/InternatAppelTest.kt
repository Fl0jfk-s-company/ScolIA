package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.time.LocalDateTime
import kotlin.test.Test
import kotlin.test.assertEquals

/** « Internat : appel de nuit » (socle 41, I10) : règles d'écran, journal hors ligne, contrat. */
class InternatAppelTest {
    private val appel = AppelNuit("a1", "2026-09-14", "soir", "internat", "ouvert", 2)
    private fun ligne(id: String, chambre: String?, marque: String? = null) =
        LigneAppelNuit(eleveId = id, nom = id, chambreCode = chambre, statut = "attendu", marque = marque)

    @Test
    fun nuit_en_cours_de_midi_a_midi() {
        assertEquals("2026-09-14", InternatAppel.nuitEnCours(LocalDateTime.of(2026, 9, 15, 0, 30)))
        assertEquals("2026-09-14", InternatAppel.nuitEnCours(LocalDateTime.of(2026, 9, 14, 21, 0)))
    }

    @Test
    fun journal_dernier_geste_et_vue() {
        val j = JournalAppelNuit()
        j.noter(PointageEnAttente("a1", "e1", "present", "2026-09-14T20:00:00Z"))
        j.noter(PointageEnAttente("a1", "e1", "absent", "2026-09-14T20:01:00Z"))
        assertEquals(1, j.enAttente().size)
        val copie = JournalAppelNuit()
        copie.importer(j.exporter())
        assertEquals(j.enAttente(), copie.enAttente())
        val v = InternatAppel.appliquer(VueAppelNuit(appel, listOf(ligne("e2", null), ligne("e1", "A1")), 0), j.enAttente())
        assertEquals(1, v.nbPointes)
        assertEquals(listOf("e1", "e2"), InternatAppel.ordonner(v.lignes).map { it.eleveId })
        assertEquals("absent", v.lignes.first { it.eleveId == "e1" }.marque)
    }

    @Test
    fun contrat() = runTest {
        ContratModule.verifier(
            "internat_appel",
            mapOf(
                "appels" to { c -> c.appelsNuit("2026-09-14") },
                "vue" to { c -> c.vueAppelNuit("a1") },
                "ouvrir" to { c -> c.ouvrirAppelNuit(OuvertureAppelNuit("2026-09-14", "soir")) },
                "pointer" to { c -> c.pointerNuit("a1", PointageNuit("e1", "present", "2026-09-14T20:00:00Z")) },
                "cloture" to { c -> c.cloturerAppelNuit("a1") },
                "validation" to { c -> c.validerAppelNuit("a1") },
            ),
        )
    }
}
