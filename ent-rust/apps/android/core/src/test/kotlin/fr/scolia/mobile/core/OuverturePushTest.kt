package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull

class OuverturePushTest {
    @Test
    fun `un message ouvre la messagerie, le reste ouvre mes notifications`() {
        assertEquals(Module.MESSAGERIE, OuverturePush.module("messagerie"))
        assertEquals(FilsClasse.MODULE, OuverturePush.module("fils_classe"))
        assertEquals(MODULE_NOTIFICATIONS, OuverturePush.module("notifications"))
        assertEquals(MODULE_NOTIFICATIONS, OuverturePush.module("n'importe quoi"))
        assertEquals(MODULE_NOTIFICATIONS, OuverturePush.module(null))
    }

    @Test
    fun `sans la messagerie on retombe sur mes notifications, sans rien d'ouvert on ne fait rien`() {
        assertEquals(Module.MESSAGERIE, OuverturePush.moduleDans("messagerie", listOf(Module.MESSAGERIE, MODULE_NOTIFICATIONS)))
        assertEquals(MODULE_NOTIFICATIONS, OuverturePush.moduleDans("messagerie", listOf(MODULE_NOTIFICATIONS)))
        assertNull(OuverturePush.moduleDans("messagerie", emptyList()))
    }

    @Test
    fun `le texte affiche est neutre`() {
        val affiche = (OuverturePush.TITRE + " " + OuverturePush.TEXTE).lowercase()
        for (mot in listOf("note", "absence", "€", "retard", "élève", "facture")) assertFalse(mot in affiche, mot)
    }
}
