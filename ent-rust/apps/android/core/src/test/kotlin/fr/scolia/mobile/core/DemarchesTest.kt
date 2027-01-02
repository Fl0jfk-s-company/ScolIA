package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull

class DemarchesTest {
    @Test
    fun seul_un_code_de_visite_est_lu() {
        val id = "3f2504e0-4f89-11d3-9a0c-0305e82c3301"
        assertEquals(id, AccueilPortesOuvertes.visite(" ENT-PO:$id\n"))
        assertNull(AccueilPortesOuvertes.visite(id))
        assertNull(AccueilPortesOuvertes.visite("ENT-PO:../../auth"))
    }

    @Test
    fun la_signature_demande_le_nom_et_la_case() {
        assertNotNull(Demarches.erreurSignature("  ", true))
        assertNotNull(Demarches.erreurSignature("Ada Martin", false))
        assertNull(Demarches.erreurSignature("Ada Martin", true))
    }

    @Test
    fun les_reinscriptions_ont_leur_ecran() {
        val espace = EspaceDemarches(listOf(ResumeDemarche("a", nature = "admission"), ResumeDemarche("b", nature = "reinscription")))
        assertEquals(listOf("a"), Demarches.admissions(espace).map { it.id })
    }
}
