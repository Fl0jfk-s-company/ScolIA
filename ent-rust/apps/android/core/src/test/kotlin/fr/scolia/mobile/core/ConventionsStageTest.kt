package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals

class ConventionsStageTest {
    private val c = MaConvention("s1", "Léa Martin", "Atelier du Port", "2027-01-04", "2027-01-08", "a_signer", true)

    @Test
    fun `avis sur l'accueil complet seulement avec les quatre notes`() {
        val notes = ConventionsStage.QUESTIONS_ACCUEIL.associate { it.first to 3 }
        assertEquals(true, ConventionsStage.avisComplet(notes))
        assertEquals(false, ConventionsStage.avisComplet(notes - "securite"))
    }

    @Test
    fun `detail et compte rendu`() {
        assertEquals("Atelier du Port · du 04/01/2027 au 08/01/2027 · À signer", ConventionsStage.detail(c))
        assertEquals("Signée", ConventionsStage.etat(c.copy(etat = "signee", aSigner = false)))
        assertEquals("Votre lien de signature est parti par courriel.", ConventionsStage.compteRendu(EnvoisConvention(1)))
    }
}
