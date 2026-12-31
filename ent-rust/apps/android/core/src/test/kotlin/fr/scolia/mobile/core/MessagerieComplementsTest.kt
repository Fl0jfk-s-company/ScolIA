package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class MessagerieComplementsTest {
    @Test
    fun le_flux_ne_relit_que_le_fil_concerne() {
        val f = FluxMessages("c", fils = listOf(FluxFil("a")))
        assertTrue(MessagerieComplements.aRelire(f, null))
        assertTrue(MessagerieComplements.aRelire(f, "a"))
        assertFalse(MessagerieComplements.aRelire(f, "b"))
        assertTrue(MessagerieComplements.aRelire(FluxMessages("c", resynchro = true), "b"))
    }

    @Test
    fun le_type_d_un_document_se_lit_dans_ses_octets() {
        assertEquals("application/pdf", MessagerieComplements.typeDocument("%PDF-1.7".toByteArray()))
        assertEquals("application/octet-stream", MessagerieComplements.typeDocument(byteArrayOf(1)))
    }
}
