package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class FichesDialogueTest {
    @Test
    fun saisieExigeUnVoeuSansDoublon() {
        assertFalse(FichesDialogue.saisieValide(listOf(null, null)))
        assertFalse(FichesDialogue.saisieValide(listOf("x", "x")))
        assertTrue(FichesDialogue.saisieValide(listOf("x", null, "y")))
    }

    @Test
    fun questionsGeneralesEtPropresALaDestination() {
        val q = listOf(
            QuestionDialogue("1", null, "texte", "Générale"),
            QuestionDialogue("2", "d1", "option", "Propre"),
            QuestionDialogue("3", "d2", "option", "Autre"),
        )
        assertEquals(listOf("1", "2"), FichesDialogue.questionsPour(q, "d1").map { it.id })
    }
}
