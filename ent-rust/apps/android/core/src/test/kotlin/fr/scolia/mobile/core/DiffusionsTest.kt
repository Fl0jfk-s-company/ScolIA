package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals

class DiffusionsTest {
    private fun d(id: String, recue: String, lu: String? = null) = DiffusionRecue(id, "Titre $id", "Texte", recue, lu)

    @Test
    fun non_lus_d_abord_puis_le_plus_recent() {
        val l = listOf(d("vieux", "2026-12-20T10:00:00Z", lu = "2026-12-20T11:00:00Z"), d("neuf-lu", "2026-12-26T10:00:00Z", lu = "2026-12-26T11:00:00Z"), d("neuf", "2026-12-25T10:00:00Z"))
        assertEquals(listOf("neuf", "neuf-lu", "vieux"), Diffusions.trier(l).map { it.diffusionId })
        assertEquals(1, Diffusions.nonLus(l))
    }

    @Test
    fun le_titre_de_section_dit_les_non_lus() {
        assertEquals("Messages de l'établissement", Diffusions.titreSection(emptyList()))
        assertEquals("Messages de l'établissement (1 non lu)", Diffusions.titreSection(listOf(d("a", "x"))))
        assertEquals("Messages de l'établissement (2 non lus)", Diffusions.titreSection(listOf(d("a", "x"), d("b", "y"))))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier("diffusions", mapOf("recues" to { c -> c.diffusionsRecues() }))
    }
}
