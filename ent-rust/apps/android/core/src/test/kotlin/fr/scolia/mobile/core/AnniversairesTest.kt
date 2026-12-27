package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class AnniversairesTest {
    @Test
    fun ligne_de_l_accueil() {
        assertNull(Anniversaires.ligne(SemaineAnniversaires(listOf(FetesJour("2026-03-02")))))
        val a = SemaineAnniversaires(
            listOf(FetesJour("2026-03-02", listOf(FeteEleve("Harry", "Potter", "3A")), listOf(FetePersonnel("Severus", "Rogue")))),
        )
        assertEquals("Anniversaires du jour : Harry Potter (3A), Severus Rogue", Anniversaires.ligne(a))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = kotlinx.coroutines.test.runTest {
        ContratModule.verifier("anniversaires", mapOf("anniversaires" to { c -> c.anniversairesDuJour() }))
    }
}
