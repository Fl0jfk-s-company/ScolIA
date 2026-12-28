package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Fils de classe et de délégués (M8b). */
class FilsClasseTest {
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    @Test
    fun personnelEtElevesMaisPasLesFamilles() {
        assertTrue(Capacites.espacePour(me("prof"), emptyList()).contient(FilsClasse.MODULE))
        assertTrue(Capacites.espacePour(me("eleve", "x1"), emptyList()).contient(FilsClasse.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(FilsClasse.MODULE))
    }

    @Test
    fun fixturesDuContratDecodeesParLeVraiClient() = runTest {
        ContratModule.verifier(
            "messagerie_classes",
            mapOf(
                "fils" to { c ->
                    val l = c.fcFils()
                    assertEquals("Classe 4B · Sortie de jeudi · 2 signalement(s) à traiter", FilsClasse.detailFil(l[0]))
                    assertNull(l[1].extrait)
                },
                "ouvrables" to { c -> assertEquals(2, c.fcOuvrables().single().delegues) },
                "detail" to { c ->
                    val d = c.fcDetail("f1")
                    assertTrue(d.peutModerer && !d.peutEcrire && d.participants.single().animateur)
                    assertEquals("Ce fil est clos : il reste lisible.", d.raisonLectureSeule)
                },
                "messages" to { c ->
                    val m = c.fcMessages("f1").single()
                    assertEquals("Message retiré ; il disait : Texte signalé", FilsClasse.texte(m))
                    assertEquals("Message retiré.", FilsClasse.texte(m.copy(corps = "")))
                },
                "ouvrir" to { c -> c.fcOuvrir(FcOuvrirBody("k", "classe", "", "Bonjour")) },
                "ecrire" to { c -> c.fcEcrire("f1", FcNouveauMessage("m1", "Bonjour")) },
            ),
        )
    }

    @Test
    fun saisieControleeAvantEnvoi() {
        assertNotNull(FilsClasse.erreurMessage("   "))
        assertNotNull(FilsClasse.erreurMessage("a".repeat(FilsClasse.CORPS_MAX + 1)))
        assertNull(FilsClasse.erreurMessage("Bonjour"))
        assertEquals(FilsClasse.intentionEnvoi("f", " a "), FilsClasse.intentionEnvoi("f", "a"))
    }
}
