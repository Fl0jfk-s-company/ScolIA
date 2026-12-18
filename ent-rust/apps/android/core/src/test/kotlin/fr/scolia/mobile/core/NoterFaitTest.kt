package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class NoterFaitTest {
    @Test fun texteVideOuTropLongRefuse() {
        assertNotNull(NoterFait.erreurTexte("   "))
        assertNull(NoterFait.erreurTexte("a".repeat(300)))
        assertNotNull(NoterFait.erreurTexte("a".repeat(301)))
        assertNull(NoterFait.erreurTexte("é".repeat(300)))
    }

    @Test fun corpsBorneEtVisibiliteOptionnelle() {
        val c = NoterFait.corps("e1", NoterFait.Sens.NEGATIVE, null, "  Bavarde  ", null)!!
        assertEquals(listOf("e1"), c.eleves)
        assertEquals("negative", c.sens)
        assertEquals("Bavarde", c.texte)
        assertNull(c.visibleFamille)
        assertNull(NoterFait.corps("e1", NoterFait.Sens.POSITIVE, null, "", true))
    }

    @Test fun categoriesActivesDansLOrdre() {
        val l = NoterFait.categories(listOf(
            CategorieFait("b", "x", "Bavardage", true, 2),
            CategorieFait("a", "y", "Aide", true, 1),
            CategorieFait("c", "z", "Ancienne", false, 0),
        ))
        assertEquals(listOf("a", "b"), l.map { it.id })
    }

    @Test fun confirmationDitCeQuiEstVu() {
        assertTrue(NoterFait.confirmation(NoterFait.Sens.POSITIVE, true, "Léa").contains("La famille le verra."))
        assertTrue(NoterFait.confirmation(NoterFait.Sens.NEGATIVE, null, "Léa").contains("ne le verra pas"))
    }

    @Test fun droitObserverAfficheLeBouton() {
        val me = Me(userId = "u", email = "a@b.c", etablissementId = "e", role = "enseignant")
        val espace = Capacites.espacePour(me, listOf(Droit("discipline.observer", "mes_classes")))
        assertTrue(espace.observe)
        assertTrue(!Capacites.espacePour(me, emptyList()).observe)
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = kotlinx.coroutines.test.runTest {
        ContratModule.verifier(
            "noter_fait",
            mapOf(
                "categories" to { c -> c.categoriesDiscipline() },
                "observations" to { c -> c.noterFait(ObservationBody(listOf("e1"), "positive", null, "A aidé un camarade")) },
            ),
        )
    }
}
